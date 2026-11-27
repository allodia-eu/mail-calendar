//! One account's connection config: the IMAP/SMTP/CalDAV endpoints and credentials a
//! host reads from its OS secure store; plus loading it from TOML.
//!
//! The config carries secrets, so it stays out of logs (see [`Secret`]) and out of version
//! control: a real host uses the OS keychain. The account-setup builder that produces this
//! TOML from a host's setup UI lives in [`crate::build_config_toml`].

use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

use engine_core::ids::{AccountId, IdError};
use engine_provider::{Credential, CredentialSource};
use provider_imap::ImapConfig;
use serde::Deserialize;

use crate::{AccountError, CertificateException, OAuthGrant, connect_log::connect_logger};

/// A secret string (password/token) that redacts itself in `Debug`, so a config
/// holding it can still derive `Debug` without leaking the secret into logs.
#[derive(Clone, Deserialize)]
pub struct Secret(String);

impl Secret {
    /// Wraps a raw secret: so a caller outside this crate (the bindings, building a
    /// [`MicrosoftConfig`](crate::MicrosoftConfig) from a freshly minted OAuth token)
    /// can construct one.
    #[must_use]
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// The underlying secret. Call only at the point of use (building a connection),
    /// never to log or display it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// How a mail connection is secured: TLS from the first byte (implicit TLS, the standard
/// secure ports 993/465), or a cleartext connection upgraded in place with `STARTTLS`
/// (ports 143/587). Mirrors the engine's `ImapSecurity`/`SmtpSecurity` (`provider-imap`),
/// which is what a config built from this ultimately selects. Defaults to implicit TLS, so
/// an account TOML that names no `security` connects exactly as before this field existed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum ConnectionSecurity {
    /// Implicit TLS: the socket is TLS-wrapped before the greeting (ports 993/465).
    #[default]
    #[serde(rename = "implicit-tls")]
    ImplicitTls,
    /// STARTTLS: connect in the clear, negotiate the TLS upgrade, then authenticate (ports
    /// 143/587). Credentials never cross the wire before the upgrade.
    #[serde(rename = "starttls")]
    StartTls,
}

/// One standards account's connection config: an IMAP mailbox with optional SMTP submission,
/// a CalDAV calendar, a CardDAV address book, or any mix of them. At least one of the three is
/// present; a config naming none is refused when it is loaded.
#[derive(Debug, Clone, Deserialize)]
pub struct AccountConfig {
    /// The IMAP mail endpoint. `None` for an account used for its calendar or contacts alone.
    #[serde(default)]
    pub imap: Option<ImapAccount>,
    /// The SMTP submission endpoint, if mail-send is configured.
    #[serde(default)]
    pub smtp: Option<SmtpAccount>,
    /// The CalDAV calendar endpoint, if calendar sync is configured.
    #[serde(default)]
    pub caldav: Option<CalDavAccount>,
    /// The CardDAV address-book endpoint, when it is not the calendar's; see
    /// [`CardDavAccount`](crate::CardDavAccount).
    #[serde(default)]
    pub carddav: Option<crate::CardDavAccount>,
    /// The browser sign-in grant, when the account authenticates by OAuth. It belongs to the
    /// account rather than to one endpoint because every endpoint presents it: IMAP, SMTP,
    /// CalDAV (and the CardDAV found beside it), JMAP, Graph and Google each ask the account's one
    /// token source for a token renewed from this grant, and none of them stores a password.
    #[serde(default)]
    pub oauth: Option<OAuthGrant>,
    /// Where the DAV password came from, when a Nextcloud sign-in issued it.
    #[serde(default)]
    pub nextcloud: Option<crate::NextcloudLogin>,
    /// Server certificates this account's owner accepted although they did not verify
    /// (`docs/certificate-exceptions.md`). Empty for every account that never met one,
    /// which is nearly all of them.
    #[serde(default, rename = "certificate_exception")]
    pub certificate_exceptions: Vec<CertificateException>,
    /// What the account is used for, its pinned id and its links: the keys every kind shares at
    /// the document's root ([`AccountShape`](crate::AccountShape)). Read by the loader beside the
    /// kind's own section.
    #[serde(skip)]
    pub shape: crate::AccountShape,
    /// The principal each DAV use named on its last successful connect, where its next connect
    /// starts ([`DavStarts`](crate::DavStarts)). Kept beside the stored config by the host, never
    /// in it: a cache of what worked, not what setup chose.
    #[serde(skip)]
    pub dav_starts: crate::DavStarts,
}

/// An IMAP endpoint: the `host:port` to dial, the TLS server name, and credentials.
///
/// **Exactly one of `password` and the account's [`oauth`](AccountConfig::oauth) grant is
/// set**, and which one is a property of the server rather than a preference: the setup screen
/// reads what the server advertises before it asks for anything
/// ([`docs/mail-oauth.md`](../../../docs/mail-oauth.md)). An account stored before OAuth existed
/// has a `password` and keeps working untouched.
#[derive(Debug, Clone, Deserialize)]
pub struct ImapAccount {
    /// The dial address, `host:port` (e.g. `imap.soverin.net:993`).
    pub addr: String,
    /// The TLS server name for SNI/verification (e.g. `imap.soverin.net`).
    pub server_name: String,
    /// The login username (the full email address). Present on both credential shapes: an
    /// OAuth account still names the mailbox its token was issued for, which is what the SASL
    /// response carries as its `authzid`.
    pub username: String,
    /// The login password (or app-specific password). `None` for an OAuth account, which
    /// stores no long-lived secret of its own.
    #[serde(default)]
    pub password: Option<Secret>,
    /// How the IMAP connection is secured; defaults to implicit TLS (port 993).
    #[serde(default)]
    pub security: ConnectionSecurity,
    /// ManageSieve's `host:port` where not the IMAP host's port 4190
    /// ([`crate::managesieve_addr`]).
    #[serde(default)]
    pub managesieve: Option<String>,
}

/// An SMTP submission endpoint over implicit TLS or STARTTLS.
#[derive(Debug, Clone, Deserialize)]
pub struct SmtpAccount {
    /// The dial address, `host:port` (e.g. `smtp.soverin.net:465`).
    pub addr: String,
    /// The TLS server name for SNI/verification (e.g. `smtp.soverin.net`).
    pub server_name: String,
    /// How the SMTP submission connection is secured; defaults to implicit TLS (port 465).
    #[serde(default)]
    pub security: ConnectionSecurity,
}

/// A CalDAV calendar endpoint, authenticating the same way the account's mail does.
#[derive(Debug, Clone, Deserialize)]
pub struct CalDavAccount {
    /// The base URL (e.g. `https://caldav.soverin.net`).
    pub base_url: String,
    /// The login username (the full email address).
    pub username: String,
    /// The login password (or app-specific password). `None` on an OAuth account, which
    /// presents the mail grant's bearer token here instead: there is no password to reuse,
    /// and the profile's `calendars` scope is requested precisely so this works
    /// ([`docs/mail-oauth.md`](../../../docs/mail-oauth.md)).
    #[serde(default)]
    pub password: Option<Secret>,
}

impl AccountConfig {
    /// Whether this account authenticates by browser sign-in rather than by a stored password.
    ///
    /// An OAuth account takes a different connect path entirely: a fresh access token is
    /// minted for every dial, and an authentication failure means "refresh and redial" rather
    /// than "the password is wrong".
    #[must_use]
    pub fn is_oauth(&self) -> bool {
        self.oauth.is_some()
    }

    /// Clones this account with `password` applied to every endpoint that shares the account's
    /// login. SMTP takes its credentials from the IMAP half, so only IMAP and CalDAV carry a
    /// secret in the stored config.
    ///
    /// On an OAuth account this is a **no-op**: there is no password to replace, and writing
    /// one would leave an account with both credentials and no way to say which is meant. The
    /// repair path for an OAuth account is a re-authorisation, not a re-typed secret.
    #[must_use]
    pub fn with_password(&self, password: &str) -> Self {
        let mut updated = self.clone();
        if updated.is_oauth() {
            return updated;
        }
        // A typed password is not one a Nextcloud sign-in issued.
        updated.nextcloud = None;
        let password = Secret::new(password.to_owned());
        if let Some(imap) = &mut updated.imap {
            imap.password = Some(password.clone());
        }
        if let Some(caldav) = &mut updated.caldav {
            caldav.password = Some(password.clone());
        }
        if let Some(carddav) = &mut updated.carddav {
            carddav.password = Some(password);
        }
        updated
    }

    /// Clones this account signing in with `password` in place of its grant, on every endpoint
    /// [`with_password`](Self::with_password) writes one to: the switch from signing in through
    /// the provider to a password.
    #[must_use]
    pub fn with_password_instead_of_grant(&self, password: &str) -> Self {
        let mut updated = self.clone();
        updated.oauth = None;
        updated.with_password(password)
    }

    /// Clones this account with `grant` replacing its OAuth grant: the re-authorisation
    /// counterpart of [`with_password`](Self::with_password), and how a rotated refresh token
    /// or a re-consent is written back.
    #[must_use]
    pub fn with_grant(&self, grant: OAuthGrant) -> Self {
        let mut updated = self.clone();
        updated.oauth = Some(grant);
        // A grant supersedes any stored password: leaving one behind would make "which
        // credential does this account use?" a question with two answers.
        if let Some(imap) = &mut updated.imap {
            imap.password = None;
        }
        if let Some(caldav) = &mut updated.caldav {
            caldav.password = None;
        }
        if let Some(carddav) = &mut updated.carddav {
            carddav.password = None;
        }
        updated
    }

    /// Serializes the account to the secure-store TOML shape, including its redacted-in-memory
    /// credentials. Manual construction keeps [`Secret`] deliberately non-serializable, so a
    /// caller cannot accidentally serialize one outside this explicit storage boundary.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::Serialize`] if TOML encoding fails.
    pub fn to_toml(&self) -> Result<String, ConfigError> {
        let mut root = toml::Table::new();
        self.shape.write_into(&mut root);
        if let Some(account) = &self.imap {
            let mut imap = server_table(&account.addr, &account.server_name, account.security);
            imap.insert("username".into(), account.username.clone().into());
            if let Some(password) = &account.password {
                imap.insert("password".into(), password.expose().to_owned().into());
            }
            crate::managesieve::write_into(&mut imap, account);
            root.insert("imap".into(), imap.into());
        }

        if let Some(smtp) = &self.smtp {
            root.insert(
                "smtp".into(),
                server_table(&smtp.addr, &smtp.server_name, smtp.security).into(),
            );
        }
        if let Some(caldav) = &self.caldav {
            let mut table = toml::Table::new();
            table.insert("base_url".into(), caldav.base_url.clone().into());
            table.insert("username".into(), caldav.username.clone().into());
            if let Some(password) = &caldav.password {
                table.insert("password".into(), password.expose().to_owned().into());
            }
            root.insert("caldav".into(), table.into());
        }
        if let Some(carddav) = &self.carddav {
            let mut table = toml::Table::new();
            table.insert("base_url".into(), carddav.base_url.clone().into());
            table.insert("username".into(), carddav.username.clone().into());
            if let Some(password) = &carddav.password {
                table.insert("password".into(), password.expose().to_owned().into());
            }
            root.insert("carddav".into(), table.into());
        }
        if let Some(grant) = &self.oauth {
            root.insert("oauth".into(), grant.to_table().into());
        }
        if let Some(login) = &self.nextcloud {
            root.insert("nextcloud".into(), login.to_table().into());
        }
        if !self.certificate_exceptions.is_empty() {
            let exceptions: Vec<toml::Value> = self
                .certificate_exceptions
                .iter()
                .map(|exception| exception.to_table().into())
                .collect();
            root.insert("certificate_exception".into(), exceptions.into());
        }
        Ok(toml::to_string(&root)?)
    }

    /// The accepted certificates in the engine's form, dropping any whose stored
    /// fingerprint cannot be read: an exception nobody can read is dropped rather than taking
    /// the account down with it.
    #[must_use]
    pub fn tls_exceptions(&self) -> Vec<engine_tls::CertificateException> {
        self.certificate_exceptions
            .iter()
            .filter_map(CertificateException::to_engine)
            .collect()
    }

    /// The engine credential for a **password** account, or `None` when this account signs in
    /// with OAuth (whose access token is minted per dial and cannot come from stored config).
    #[must_use]
    pub fn imap_password_credentials(&self) -> Option<Credential> {
        let imap = self.imap.as_ref()?;
        imap.password
            .as_ref()
            .map(|password| Credential::password(&imap.username, password.expose()))
    }

    /// The login the account is known by: its mailbox's, else its calendar's, else its address
    /// book's. The address it is shown as and sends as, where it sends at all.
    #[must_use]
    pub fn username(&self) -> &str {
        self.imap
            .as_ref()
            .map(|imap| imap.username.as_str())
            .or_else(|| self.caldav_endpoint().map(|endpoint| endpoint.username))
            .or_else(|| self.carddav_endpoint().map(|endpoint| endpoint.username))
            .unwrap_or_default()
    }

    /// Builds the engine [`ImapConfig`] for this account, asking `credentials` for what to
    /// present on every connection it dials and every submission, and wiring SMTP submission
    /// when configured.
    ///
    /// A source rather than a credential because an OAuth account's is **not stored**: its
    /// access token expires within the hour while the account's connections are dialled for as
    /// long as the app runs. [`imap_credential_source`](crate::imap_credential_source) gives the
    /// account's.
    ///
    /// Every connection built from it is traced by its connect observer, and the account's mail
    /// rules are reached over ManageSieve ([`crate::managesieve_addr`]).
    ///
    /// # Errors
    ///
    /// Returns [`AccountError::NoImap`] for an account without a mailbox.
    pub fn imap_config(
        &self,
        credentials: Arc<dyn CredentialSource>,
    ) -> Result<ImapConfig, AccountError> {
        let imap = self.imap.as_ref().ok_or(AccountError::NoImap)?;
        let mut config = ImapConfig::from_credential_source(
            imap.addr.clone(),
            imap.server_name.clone(),
            credentials,
        )
        .with_connect_observer(connect_logger("imap"))
        .with_managesieve(crate::managesieve_addr(imap), imap.server_name.clone());
        if imap.security == ConnectionSecurity::StartTls {
            config = config.with_starttls();
        }
        Ok(match &self.smtp {
            Some(smtp) => match smtp.security {
                ConnectionSecurity::ImplicitTls => {
                    config.with_smtp_tls(smtp.addr.clone(), smtp.server_name.clone())
                }
                ConnectionSecurity::StartTls => {
                    config.with_smtp_starttls(smtp.addr.clone(), smtp.server_name.clone())
                }
            },
            None => config,
        })
    }

    /// What this account is used for: its stored choice, or what its endpoints have always
    /// meant (its mailbox, plus its calendar and the address book beside it when it has them),
    /// with Talk meetings for an account a Nextcloud sign-in made.
    #[must_use]
    pub fn capabilities(&self) -> crate::Capabilities {
        let with_calendar = self.caldav.is_some();
        let with_contacts = with_calendar || self.carddav.is_some();
        self.shape.capabilities_or(
            [
                self.imap.is_some().then_some(crate::Capability::Mail),
                with_calendar.then_some(crate::Capability::Calendar),
                with_contacts.then_some(crate::Capability::Contacts),
                // A Nextcloud sign-in's account makes Talk meetings unless switched off.
                self.nextcloud.as_ref().map(|_| crate::Capability::Meetings),
            ]
            .into_iter()
            .flatten(),
        )
    }

    /// This account's id: the one pinned in its stored config when there is one, and otherwise
    /// the one [`derived_account_id`](Self::derived_account_id) derives. A pinned id is what lets
    /// the settings it was derived from be edited without the account becoming another one.
    ///
    /// # Errors
    ///
    /// Returns [`IdError`] only if there is no pinned id and the derived one is empty.
    pub fn account_id(&self) -> Result<AccountId, IdError> {
        match &self.shape.id {
            Some(id) => Ok(id.clone()),
            None => self.derived_account_id(),
        }
    }

    /// Derives this account's stable [`AccountId`] from its IMAP login: the **username
    /// and host together**, both **lowercased**. The host disambiguates the same username
    /// on different servers (e.g. `alice@example.com` on two providers), and lowercasing
    /// makes the id stable across case drift in the typed username, since neither IMAP
    /// usernames nor hostnames are case-sensitive in practice. Hostnames never contain
    /// `@`, so `username@host` splits back unambiguously; distinct `(username, host)`
    /// pairs never collide. This id scopes everything in the shared engine store, so it
    /// must be the same for "the same mailbox" across launches.
    ///
    /// # Errors
    ///
    /// Returns [`IdError`] only if the derived id is empty (an empty username and host).
    pub fn derived_account_id(&self) -> Result<AccountId, IdError> {
        let Some(imap) = &self.imap else {
            return self.dav_account_id();
        };
        let username = imap.username.trim().to_lowercase();
        let host = imap.server_name.trim().to_lowercase();
        AccountId::try_from(format!("{username}@{host}").as_str())
    }
}

fn server_table(addr: &str, server_name: &str, security: ConnectionSecurity) -> toml::Table {
    let mut table = toml::Table::new();
    table.insert("addr".into(), addr.to_owned().into());
    table.insert("server_name".into(), server_name.to_owned().into());
    if security == ConnectionSecurity::StartTls {
        table.insert("security".into(), "starttls".into());
    }
    table
}

/// Loads an [`AccountConfig`] from a TOML file at `path`.
///
/// # Errors
///
/// Returns [`ConfigError`] if the file cannot be read or is not valid config.
pub fn load(path: impl AsRef<Path>) -> Result<AccountConfig, ConfigError> {
    let text = std::fs::read_to_string(path)?;
    load_str(&text)
}

/// Parses an [`AccountConfig`] from a TOML string: the in-memory form a host reads
/// from its OS secure store (Keychain / Android Keystore) rather than a
/// plaintext file on disk.
///
/// # Errors
///
/// Returns [`ConfigError`] if the text is not valid config.
pub fn load_str(text: &str) -> Result<AccountConfig, ConfigError> {
    let mut config: AccountConfig = toml::from_str(text)?;
    if config.imap.is_none() && config.caldav.is_none() && config.carddav.is_none() {
        return Err(ConfigError::NoEndpoint);
    }
    config.shape = crate::AccountShape::read(text)?;
    Ok(config)
}

/// The default config path, `$HOME/.config/mailcal/account.toml`.
#[must_use]
pub fn default_path() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_default(PathBuf::from);
    home.join(".config/mailcal/account.toml")
}

/// An error loading account config.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The config file could not be read.
    #[error("reading config: {0}")]
    Io(#[from] std::io::Error),
    /// The config file was not valid TOML / the expected shape.
    #[error("parsing config: {0}")]
    Parse(#[from] toml::de::Error),
    /// A required account-setup field was empty.
    #[error("missing required field: {0}")]
    Incomplete(&'static str),
    /// The config names no server: an account needs an `[imap]`, `[caldav]` or `[carddav]`
    /// section.
    #[error("the account names no server: it needs an [imap], [caldav] or [carddav] section")]
    NoEndpoint,
    /// An edit the account cannot take, and why.
    #[error("{0}")]
    Refused(&'static str),
    /// The setup fields could not be serialized to TOML.
    #[error("serializing config: {0}")]
    Serialize(#[from] toml::ser::Error),
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
