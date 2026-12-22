//! Switching an account between a password and signing in through its provider, and signing a
//! signed-in account in again (`docs/accounts.md` rule 17).
//!
//! The account keeps its id, uses, links, settings and mail: only the credential changes, and
//! the new one connects before it is stored. Every route ends in
//! [`MailcalApp::install_credential`], which is the replacement a repaired password goes through,
//! so a switch that fails leaves the account exactly as it was.

use std::sync::Arc;

use engine_api::addresses_match;
use mailcal_account::{
    AccountConfig, ImapAuth, ImapAuthQuery, JmapAccountConfig, Secret, SetupRecommendation,
};
use serde::{Deserialize, Serialize};

use crate::{
    ImapLoginRequest, MailcalApp, MailcalError, account_registry::SignInConfig,
    autodetect::WatchedResolver,
};

/// Which ways in an account's server accepts, which its page's Sign-in section is decided from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSignInOptions {
    /// Whether the account can sign in through its provider: switched to from a password, or
    /// signed in again when it already does.
    pub sign_in: bool,
    /// The provider's name for that button, when this build holds a registration naming one.
    pub provider_label: Option<String>,
    /// Whether the account can sign in with a password: kept, or switched to from signing in.
    pub password: bool,
    /// Whether the account can sign in with Nextcloud: a calendar and contacts account a
    /// Nextcloud sign-in made, signed in again that way, or one with a typed password whose server
    /// answers as Nextcloud, switched over (`docs/nextcloud-sign-in.md`). Started with
    /// [`MailcalApp::begin_account_nextcloud_sign_in`].
    pub nextcloud: bool,
}

/// The browser half of signing an existing account in: the URL to open in the platform auth
/// session, and the handle to pass back to [`MailcalApp::complete_account_sign_in`].
#[derive(Debug, Clone)]
pub struct AccountSignInStart {
    /// The authorization URL to open.
    pub authorization_url: String,
    /// Opaque; hand it back unchanged.
    pub pending: String,
    /// The calendar and contacts uses a switch from a password would lose: this sign-in does not
    /// reach their server. When it names any, the client asks what becomes of them before it
    /// opens the browser, and passes the answer to `complete_account_sign_in`
    /// (`docs/accounts.md` rule 18).
    pub unreached: Vec<crate::AccountCapability>,
}

/// The pending sign-in of the kind the account is, round-tripped through the host.
#[derive(Serialize, Deserialize)]
enum PendingSignIn {
    Imap(String),
    Jmap(String),
}

/// An account's config with its new credential, before it has connected. Unboxed, as
/// `ConnectedAccount` is: there is one per switch, and it is moved straight into the dial.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Replacement {
    Imap(AccountConfig),
    Jmap(JmapAccountConfig),
}

/// Not exported: a client sends `AccountPageIntent::SignIn`, which runs these off its thread.
/// Public for the integration tests.
impl MailcalApp {
    /// Starts signing `account_id` in through its provider: again, from its stored grant and with
    /// no discovery, when it already signs in that way; for the first time, discovered as setup
    /// discovers it, when it signs in with a password. The browser targets the account's own
    /// address.
    ///
    /// **Blocking** (discovery and registration for a password account); call it off the UI
    /// thread.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] for an unknown account, one Settings cannot switch, or a
    /// server that offers no sign-in, and [`MailcalError::Connect`] when discovery fails.
    pub fn begin_account_sign_in(
        &self,
        account_id: String,
        redirect_uri: String,
    ) -> Result<AccountSignInStart, MailcalError> {
        let (pending, authorization_url, unreached) = match self.switchable(&account_id)? {
            SignInConfig::Imap(config) => {
                let start = match &config.oauth {
                    Some(grant) => self.sign_in_again(&config, grant)?,
                    None => {
                        let request = self.imap_login_request(&account_id, &config)?;
                        self.begin_imap_login(request, redirect_uri)?
                    }
                };
                (
                    PendingSignIn::Imap(start.pending),
                    start.authorization_url,
                    if config.is_oauth() {
                        Vec::new()
                    } else {
                        start.unreached
                    },
                )
            }
            SignInConfig::Jmap(config) => {
                let start = if config.is_oauth() {
                    self.begin_jmap_reauth(account_id)?
                } else {
                    self.begin_jmap_login(
                        config.email.clone(),
                        Some(config.base_url.clone()),
                        redirect_uri,
                    )?
                };
                (
                    PendingSignIn::Jmap(start.pending),
                    start.authorization_url,
                    Vec::new(),
                )
            }
        };
        Ok(AccountSignInStart {
            authorization_url,
            pending: serde_json::to_string(&pending)
                .map_err(|err| MailcalError::Config(err.to_string()))?,
            unreached,
        })
    }

    /// Completes a sign-in [`MailcalApp::begin_account_sign_in`] started: exchanges the redirect
    /// for a grant, puts it on `account_id` in place of its password or its old grant, connects
    /// with it and stores it, and runs the calendar and contacts rule again over it. `unreached`
    /// is the answer to the question `AccountSignInStart::unreached` raised, and is required when
    /// it named anything.
    ///
    /// **Blocking** (token exchange and a connect); call it off the UI thread.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] for a malformed `pending`, an account that is gone, or a
    /// server that says the sign-in was for another account; [`MailcalError::SignInRefused`] or
    /// [`MailcalError::Connect`] when the grant does not connect. The account is unchanged on
    /// every failure.
    pub fn complete_account_sign_in(
        &self,
        account_id: String,
        pending: String,
        callback_url: String,
        unreached: Option<crate::UnreachedUses>,
    ) -> Result<(), MailcalError> {
        let pending: PendingSignIn =
            serde_json::from_str(&pending).map_err(|err| MailcalError::Config(err.to_string()))?;
        let replacement = match (pending, self.switchable(&account_id)?) {
            (PendingSignIn::Imap(pending), SignInConfig::Imap(config)) => {
                let signed_in = self.exchange_imap_login(pending, callback_url)?;
                named_as(
                    signed_in.username.as_deref(),
                    config.oauth.as_ref(),
                    config.username(),
                )?;
                let grant = signed_in.grant.replacing(config.oauth.as_ref());
                let signed = config.with_grant(grant);
                return self.install_signed_in(&account_id, &config, signed, unreached);
            }
            (PendingSignIn::Jmap(pending), SignInConfig::Jmap(config)) => {
                let (fresh, named) = self.exchange_jmap_login(pending, callback_url)?;
                named_as(named.as_deref(), config.oauth.as_ref(), &config.email)?;
                Replacement::Jmap(JmapAccountConfig {
                    oauth: fresh
                        .oauth
                        .map(|grant| grant.replacing(config.oauth.as_ref())),
                    password: None,
                    token: None,
                    ..*config
                })
            }
            _ => {
                return Err(MailcalError::Config(
                    "that sign-in was started for another account".to_owned(),
                ));
            }
        };
        self.install_credential(&account_id, replacement, None, &[])
    }
}

#[uniffi::export]
impl MailcalApp {
    /// Puts the credential of `config_toml`, a config a setup just produced for the mailbox
    /// `account_id` already is, on that account: what the "This account is already set up"
    /// refusal offers, so the sign-in or password just given replaces the existing account's
    /// rather than being thrown away.
    ///
    /// **Blocking** (a connect); call it off the UI thread.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] when `config_toml` does not parse or is for another
    /// mailbox, and the errors of [`MailcalApp::switch_account_to_password`] otherwise. A grant
    /// that does not reach the account's calendar or contacts needs `unreached`, as
    /// `complete_account_sign_in` does.
    #[uniffi::method(default(unreached = None))]
    pub fn use_credential_from(
        &self,
        account_id: String,
        config_toml: String,
        unreached: Option<crate::UnreachedUses>,
    ) -> Result<(), MailcalError> {
        let replacement = match self.switchable(&account_id)? {
            SignInConfig::Imap(config) => {
                let fresh = mailcal_account::load_str(&config_toml)
                    .map_err(|err| MailcalError::Config(err.to_string()))?;
                same_mailbox(fresh.derived_account_id(), config.derived_account_id())?;
                // A calendar or address book set up without mail carries its password on the DAV
                // endpoint alone.
                let password = fresh
                    .imap
                    .and_then(|imap| imap.password)
                    .or_else(|| fresh.caldav.and_then(|caldav| caldav.password))
                    .or_else(|| fresh.carddav.and_then(|carddav| carddav.password));
                match (fresh.oauth, password) {
                    (Some(grant), _) => {
                        let signed = config.with_grant(grant);
                        return self.install_signed_in(&account_id, &config, signed, unreached);
                    }
                    (None, Some(password)) => {
                        Replacement::Imap(config.with_password_instead_of_grant(password.expose()))
                    }
                    (None, None) => {
                        return Err(MailcalError::Config(
                            "that setup carries no credential".to_owned(),
                        ));
                    }
                }
            }
            SignInConfig::Jmap(config) => {
                let fresh = mailcal_account::load_jmap_str(&config_toml)
                    .map_err(|err| MailcalError::Config(err.to_string()))?;
                same_mailbox(fresh.derived_account_id(), config.derived_account_id())?;
                Replacement::Jmap(JmapAccountConfig {
                    oauth: fresh.oauth,
                    password: fresh.password,
                    token: fresh.token,
                    ..*config
                })
            }
        };
        self.install_credential(&account_id, replacement, None, &[])
    }
}

impl MailcalApp {
    /// Which ways in `account_id`'s server accepts: signing in through the provider where setup
    /// would offer it, and a password where the server names a password mechanism (for JMAP,
    /// where setup offers its secret field, which is everywhere). Nothing for an unknown account
    /// and for Microsoft and Google, which sign in again through their own consent.
    ///
    /// **Blocking** (detection, a capability probe and issuer discovery, each bounded). Never
    /// fails: an unanswered question offers nothing. Not exported: the account's page asks it in
    /// the background ([`crate::AccountSignIn`]).
    pub fn account_sign_in_options(&self, account_id: String) -> AccountSignInOptions {
        match self.registry.sign_in_config(&account_id) {
            Some(SignInConfig::Imap(config)) if config.imap.is_none() => {
                self.calendar_sign_in_options(&config)
            }
            Some(SignInConfig::Imap(config)) => self.imap_sign_in_options(&account_id, &config),
            Some(SignInConfig::Jmap(config)) => AccountSignInOptions {
                sign_in: config.is_oauth()
                    || self
                        .jmap_oauth_available(config.email.clone(), Some(config.base_url.clone())),
                provider_label: None,
                password: true,
                nextcloud: false,
            },
            None => no_options(),
        }
    }

    /// Switches `account_id` to signing in with `password`, in place of its grant: tests it
    /// against the account's servers, then stores it and drops the grant.
    ///
    /// **Blocking** (a connect). Not exported: a client sends a typed password as
    /// `AccountPageIntent::UsePassword`, which runs this off its thread.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] for an empty password or an account Settings cannot
    /// switch, [`MailcalError::SignInRefused`] when the server refuses it, and
    /// [`MailcalError::Connect`] when it cannot be reached. The account is unchanged on every
    /// failure.
    pub fn switch_account_to_password(
        &self,
        account_id: String,
        password: String,
    ) -> Result<(), MailcalError> {
        if password.is_empty() {
            return Err(MailcalError::Config("the password is empty".to_owned()));
        }
        let replacement = match self.switchable(&account_id)? {
            SignInConfig::Imap(config) => {
                Replacement::Imap(config.with_password_instead_of_grant(&password))
            }
            SignInConfig::Jmap(config) => Replacement::Jmap(JmapAccountConfig {
                password: Some(Secret::new(password)),
                token: None,
                oauth: None,
                ..*config
            }),
        };
        self.install_credential(&account_id, replacement, None, &[])
    }

    /// `account_id`'s config, when Settings can switch its sign-in.
    pub(crate) fn switchable(&self, account_id: &str) -> Result<SignInConfig, MailcalError> {
        self.registry.sign_in_config(account_id).ok_or_else(|| {
            MailcalError::Config("this account's sign-in cannot be switched here".to_owned())
        })
    }

    /// The IMAP half of [`MailcalApp::account_sign_in_options`].
    fn imap_sign_in_options(
        &self,
        account_id: &str,
        config: &AccountConfig,
    ) -> AccountSignInOptions {
        let Some(imap) = &config.imap else {
            return no_options();
        };
        let mut query = ImapAuthQuery {
            imap_host: imap.addr.clone(),
            imap_security: imap.security,
            email: imap.username.clone(),
            autoconfig_issuer: None,
        };
        if config.is_oauth() {
            let password = self
                .runtime
                .block_on(|| mailcal_account::imap_offers_password(&query));
            let provider_label = mailcal_oauth::provider_for_host(
                &mailcal_oauth::static_mail_providers(),
                &imap.server_name,
            )
            .map(|provider| provider.label.to_owned());
            return AccountSignInOptions {
                sign_in: true,
                provider_label,
                password,
                nextcloud: false,
            };
        }
        query.autoconfig_issuer =
            self.autoconfig_issuer(account_id, &imap.username, &imap.server_name);
        let decided = self
            .runtime
            .block_on(|| mailcal_account::decide_imap_auth(&query));
        let (sign_in, provider_label) = match decided {
            ImapAuth::SignIn { provider_label, .. } => (true, provider_label),
            ImapAuth::RegistrationNeeded { .. } | ImapAuth::Password => (false, None),
        };
        AccountSignInOptions {
            sign_in,
            provider_label,
            password: true,
            nextcloud: false,
        }
    }

    /// The issuer the provider's own autoconfig names for `email`, when detection finds the
    /// account's mail server there: what setup would have started a sign-in from. Looked for
    /// once per registration of `account_id`, by whichever of the options and the sign-in asks
    /// first, through the host's DNS as setup's detection is: a domain whose provider is found
    /// through its MX record names another issuer, or none, without it. So an answer is kept only
    /// when DNS answered every lookup, and not when it was given before the host handed its DNS
    /// over or while a lookup failed.
    fn autoconfig_issuer(
        &self,
        account_id: &str,
        email: &str,
        server_name: &str,
    ) -> Option<String> {
        if let Some(issuer) = self.registry.sign_in_issuer(account_id) {
            return issuer;
        }
        let watched = self.dns_resolver().map(WatchedResolver::over);
        let resolver = watched
            .clone()
            .map(|watched| watched as Arc<dyn mailcal_autodetect::MxResolver>);
        let issuer = match self.detect_route_with(email, resolver) {
            SetupRecommendation::Imap {
                imap_host,
                oauth_issuer,
                ..
            } if crate::imap_oauth::host_only(&imap_host).eq_ignore_ascii_case(server_name) => {
                oauth_issuer
            }
            _ => None,
        };
        if watched.is_some_and(|watched| watched.answered_every_lookup()) {
            self.registry
                .remember_sign_in_issuer(account_id, issuer.clone());
        }
        issuer
    }

    /// The sign-in request setup would have built for the password account `config`.
    fn imap_login_request(
        &self,
        account_id: &str,
        config: &AccountConfig,
    ) -> Result<ImapLoginRequest, MailcalError> {
        let imap = config.imap.as_ref().ok_or_else(|| {
            MailcalError::Config("this account signs in to no mailbox".to_owned())
        })?;
        Ok(ImapLoginRequest {
            email: imap.username.clone(),
            imap_host: imap.addr.clone(),
            smtp_host: config.smtp.as_ref().map(|smtp| smtp.addr.clone()),
            caldav_base_url: config.caldav.as_ref().map(|caldav| caldav.base_url.clone()),
            imap_security: Some(imap.security.into()),
            smtp_security: config.smtp.as_ref().map(|smtp| smtp.security.into()),
            oauth_issuer: self.autoconfig_issuer(account_id, &imap.username, &imap.server_name),
            carddav_base_url: config
                .carddav
                .as_ref()
                .map(|carddav| carddav.base_url.clone()),
            uses: Some(
                config
                    .capabilities()
                    .iter()
                    .map(crate::AccountCapability::from)
                    .collect(),
            ),
        })
    }
}

/// Refuses a sign-in whose server named another account in its token response (`username`,
/// draft-ietf-mailmaint-oauth-public §3.5) than the one `stored` was issued for, or, where no
/// earlier sign-in was named, than `address`. Nothing to check when it named none.
///
/// The earlier name decides because the profile makes it the account's identity: a person who
/// typed an alias of their login name is named by the login name every time.
///
/// # Errors
///
/// Returns [`MailcalError::DifferentAccount`] when the named account is another one.
pub(crate) fn named_as(
    named: Option<&str>,
    stored: Option<&mailcal_account::OAuthGrant>,
    address: &str,
) -> Result<(), MailcalError> {
    let expected = stored
        .and_then(|grant| grant.signed_in_as.as_deref())
        .unwrap_or(address);
    match named {
        Some(named) if !addresses_match(named, expected) => {
            log::warn!("sign-in: the server issued the grant for another account; discarding it");
            Err(MailcalError::DifferentAccount)
        }
        _ => Ok(()),
    }
}

/// Refuses a credential set up for another mailbox than the account it would replace.
fn same_mailbox<E: std::fmt::Display>(
    fresh: Result<engine_api::AccountId, E>,
    existing: Result<engine_api::AccountId, E>,
) -> Result<(), MailcalError> {
    let to_error = |err: E| MailcalError::Config(err.to_string());
    if fresh.map_err(to_error)? == existing.map_err(to_error)? {
        Ok(())
    } else {
        Err(MailcalError::DifferentAccount)
    }
}

pub(crate) const fn no_options() -> AccountSignInOptions {
    AccountSignInOptions {
        sign_in: false,
        provider_label: None,
        password: false,
        nextcloud: false,
    }
}

#[cfg(test)]
#[path = "account_sign_in_tests.rs"]
mod tests;
