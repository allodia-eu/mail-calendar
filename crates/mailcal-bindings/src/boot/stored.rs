//! Preparing the host's **stored** accounts for boot: kind detection, and the offline construction
//! of one account's id, identity, and re-connection state.
//!
//! There is no connect here any more. There used to be: a whole second implementation of "open an
//! account of family X", used only by the headless background worker, which had to independently
//! get the registry ordering right and did not. Dialing now happens in exactly one place
//! ([`AccountDial`](crate::account_registry::AccountDial)), and this module's job is the part that
//! must come *before* it: parse the config, derive the id, build the account's **one** token
//! source, and hand back an entry for the registry.
//!
//! Also every stored account prepared so, in the order the app lists them ([`prepare_accounts`]).
//!
//! Split out of `boot.rs` to keep each file under the 500-line limit; no FFI macros live here.

use std::{collections::HashSet, sync::Arc};

use engine_api::{AccountId, Provider, TimeZoneId};
use mailcal_account::{GraphTokenSource, ImapConnections, OAuthGrant, TokenSink};
use mailcal_app::Account;

use super::opened_by;
use crate::{
    BoxedAccount, ConnectedAccount, MailcalError, SharedRegistry,
    account_registry::{ConnectFailure, Live, OpenedAccount, SignIn},
};

/// Builds one stored account **offline**; its id, identity, and re-connection state derived from
/// the config with no network at all.
///
/// Called for every account in both boot modes, before anything dials: the interactive app lists
/// the placeholder and paints its cached mail immediately, and the headless worker dials it a
/// moment later. The account comes back with empty providers (exactly like a failed dial), ready
/// for the dial to fill in.
///
/// The token source it builds is the account's **only** one in this core, and the entry it returns
/// carries it. A second source over the same refresh token would be two independent refreshers of
/// one credential (the replay a ratcheting server revokes a grant for) which is why the dial
/// reuses this one rather than building its own.
///
/// `sign_in` is the account's when the config keeps the sign-in it has, whose tokens the new
/// source then shares; `None` for a sign-in of its own. Getting it wrong is silent for an hour and
/// then permanent.
///
/// # Errors
///
/// Returns [`MailcalError`] only if the config cannot be loaded, its id cannot be derived, or its
/// token source cannot be built; all fatal for that one account, which then cannot be listed at
/// all.
pub(crate) fn prepare_stored_account(
    config_toml: &str,
    sink: &Arc<dyn TokenSink>,
    sign_in: Option<SignIn>,
) -> Result<PreparedAccount, MailcalError> {
    StoredConfig::parse(config_toml)?.prepare(sink, sign_in)
}

/// Why a stored config was left out at boot, worded for the diagnostic log.
///
/// Never the error's own text: a TOML parse error quotes the line it failed on, and in a stored
/// config that line can hold a password or a refresh token.
pub(crate) const fn skip_reason(err: &MailcalError) -> &'static str {
    match err {
        MailcalError::Config(_) => "its stored settings are incomplete or malformed",
        MailcalError::Engine(_) => "no account id could be derived from its stored settings",
        _ => "its sign-in could not be prepared",
    }
}

/// A stored config parsed and its id derived, before any token source exists for it.
pub(crate) struct StoredConfig {
    id: AccountId,
    stored: ConnectedAccount,
}

impl StoredConfig {
    /// Detects the config's kind, loads it and derives its id.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] if the config cannot be loaded and
    /// [`MailcalError::Engine`] if its id cannot be derived.
    pub(crate) fn parse(config_toml: &str) -> Result<Self, MailcalError> {
        let load = |err: mailcal_account::ConfigError| MailcalError::Config(err.to_string());
        let stored = if is_microsoft_toml(config_toml) {
            let config = mailcal_account::load_microsoft_str(config_toml).map_err(load)?;
            ConnectedAccount::Microsoft { config }
        } else if is_google_toml(config_toml) {
            let config = mailcal_account::load_google_str(config_toml).map_err(load)?;
            ConnectedAccount::Google { config }
        } else if is_jmap_toml(config_toml) {
            let config = mailcal_account::load_jmap_str(config_toml).map_err(load)?;
            ConnectedAccount::jmap_account(config)
        } else {
            let config = mailcal_account::load_str(config_toml).map_err(load)?;
            ConnectedAccount::imap_account(config)
        };
        let id = match &stored {
            ConnectedAccount::Microsoft { config } => config.account_id(),
            ConnectedAccount::Google { config } => config.account_id(),
            ConnectedAccount::Jmap { config, .. } => config.account_id(),
            ConnectedAccount::Imap { config, .. } => config.account_id(),
        }
        .map_err(|err| MailcalError::Engine(err.to_string()))?;
        Ok(Self { id, stored })
    }

    /// The id the account is keyed by.
    pub(crate) const fn id(&self) -> &AccountId {
        &self.id
    }

    /// The id the account's own settings derive, whatever id is pinned; `None` when none derives.
    pub(crate) fn derived_account_id(&self) -> Option<AccountId> {
        self.stored.derived_account_id()
    }

    /// Builds the account's one token source and the entry the registry takes, signed in as
    /// [`prepare_stored_account`] says.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError`] if the token source cannot be built.
    pub(crate) fn prepare(
        self,
        sink: &Arc<dyn TokenSink>,
        sign_in: Option<SignIn>,
    ) -> Result<PreparedAccount, MailcalError> {
        let Self { id, stored } = self;
        let live = open(&id, &stored, sink, sign_in)?;
        Ok(PreparedAccount {
            account: placeholder(id, &stored),
            opened: OpenedAccount::new(stored, live),
        })
    }
}

/// What this core needs to use the account `stored`: a token source reporting to `sink` for one
/// that signs in with a grant, and an IMAP account's connections. Neither opens a socket yet.
fn open(
    id: &AccountId,
    stored: &ConnectedAccount,
    sink: &Arc<dyn TokenSink>,
    sign_in: Option<SignIn>,
) -> Result<Live, MailcalError> {
    let credential = match &sign_in {
        Some(SignIn::Grant(credential)) => Some(credential.clone()),
        Some(SignIn::Secret(_)) | None => None,
    };
    let report = Some(Arc::clone(sink));
    let standards = |grant: Option<&OAuthGrant>, username: &str, protocol, credential| {
        grant
            .map(|grant| {
                mailcal_account::oauth_token_source(
                    grant,
                    id.clone(),
                    username,
                    Some(Arc::clone(sink)),
                    credential,
                    protocol,
                )
            })
            .transpose()
    };
    let tokens = match stored {
        ConnectedAccount::Microsoft { config } => {
            GraphTokenSource::new(config, id.clone(), report, credential).map(Some)
        }
        ConnectedAccount::Google { config } => {
            mailcal_account::google_token_source(config, id.clone(), report, credential).map(Some)
        }
        ConnectedAccount::Jmap { config, .. } => {
            standards(config.oauth.as_ref(), &config.email, "jmap", credential)
        }
        ConnectedAccount::Imap { config, .. } => {
            standards(config.oauth.as_ref(), config.username(), "imap", credential)
        }
    }
    .map_err(|err| MailcalError::Connect(err.to_string()))?;
    let connections = matches!(stored, ConnectedAccount::Imap { .. }).then(ImapConnections::new);
    Ok(Live::new(sign_in, tokens, connections))
}

/// The provider-less account the app lists for `connected` before its dial lands: named from its
/// config, and in the mail surfaces only when it opens its mail.
pub(crate) fn placeholder(id: AccountId, connected: &ConnectedAccount) -> BoxedAccount {
    Account {
        id,
        providers: Vec::new().into(),
        calendar_provider: None,
        meetings: None,
        contact_providers: Vec::new(),
        identity: connected.identity(),
        // Listed before its dial lands: what its calendar holds is not known yet.
        dialled: false,
        uses_mail: connected
            .opened_capabilities()
            .contains(mailcal_account::Capability::Mail),
    }
}

/// One stored account prepared offline: the provider-less placeholder [`BoxedAccount`] the app
/// lists, and the [`OpenedAccount`] the registry takes.
pub(crate) struct PreparedAccount {
    pub(crate) account: BoxedAccount,
    pub(crate) opened: OpenedAccount,
}

/// Whether a stored config TOML is a Microsoft (OAuth) account; it parses as a `[microsoft]`
/// config. An IMAP config has no such section and fails this parse.
fn is_microsoft_toml(config_toml: &str) -> bool {
    mailcal_account::load_microsoft_str(config_toml).is_ok()
}

/// Whether a stored config TOML is a Google (OAuth) account; it parses as a `[google]` config. The
/// kinds are disjoint (each names a distinct top-level section), so a Microsoft / IMAP / JMAP
/// config has no `[google]` section and fails this parse.
fn is_google_toml(config_toml: &str) -> bool {
    mailcal_account::load_google_str(config_toml).is_ok()
}

/// Whether a stored config TOML is a JMAP account; it parses as a `[jmap]` config. The four kinds
/// are disjoint: an IMAP (`[imap]`), Microsoft (`[microsoft]`), or Google (`[google]`) config has
/// no `[jmap]` section and fails this parse, and vice versa.
pub(crate) fn is_jmap_toml(config_toml: &str) -> bool {
    mailcal_account::load_jmap_str(config_toml).is_ok()
}

/// Binds a Microsoft account's Graph calendar provider, which serves every calendar.
///
/// Returns the providers or the failure, **and** whether the failure was a *scope-denied* `403`;
/// i.e. the account's OAuth grant predates the `Calendars.ReadWrite` scope, so the user must
/// **re-authenticate** to enable calendar (as opposed to a transient failure, which just retries on
/// the next sync). The caller records that as a per-account re-consent prompt.
pub(crate) async fn connect_graph_calendars(
    id: &AccountId,
    tokens: Arc<GraphTokenSource>,
    display_zone: TimeZoneId,
    shared: Option<&engine_api::SharedAccountId>,
) -> (Result<Vec<Box<dyn Provider>>, ConnectFailure>, bool) {
    match mailcal_account::connect_graph_calendar_provider(id, tokens, display_zone, shared).await {
        Ok(provider) => (Ok(vec![provider]), false),
        Err(err @ mailcal_account::AccountError::CalendarAccessDenied(_)) => {
            log::warn!("graph: calendar access denied; re-authentication needed: {err}");
            (Err(ConnectFailure::from(err)), true)
        }
        Err(err) => {
            log::warn!("graph: calendar connect failed: {err}");
            (Err(ConnectFailure::from(err)), false)
        }
    }
}

#[cfg(test)]
#[path = "stored_tests.rs"]
mod tests;

/// Every stored account, prepared **offline**: the provider-less placeholder the app lists (and
/// paints cached mail for), plus any config too corrupt to derive an id from.
pub(super) struct Prepared {
    pub(super) accounts: Vec<BoxedAccount>,
    pub(super) account_errors: Vec<String>,
}

/// Parses every stored config, builds each account's **one** token source, and registers it; all
/// with **no network at all**.
///
/// This is the step both boot modes now share, and the reason they can: registration is a property
/// of *preparing* an account, not of dialing one, so there is no ordering left for a caller to get
/// wrong. The headless worker used to dial first and register afterwards, which dropped every
/// refresh-token rotation of a cold pass and cost a real account its grant.
///
/// A config too corrupt to derive an id from is recorded as an error and skipped; it cannot be
/// listed at all, and it is never registered, because the parse fails first.
pub(super) fn prepare_accounts(
    registry: &SharedRegistry,
    sink: &Arc<dyn TokenSink>,
    configs: &[String],
) -> Prepared {
    let mut accounts = Vec::with_capacity(configs.len());
    let mut account_errors = Vec::new();
    // Those another core of this process had already, which it knows best.
    let mut shared = HashSet::new();
    for (position, config_toml) in configs.iter().enumerate() {
        match open_stored(registry, sink, config_toml, &mut shared) {
            Ok(None) => {}
            Ok(Some(account)) => {
                let id = account.id.as_str().to_owned();
                // One account per id. A host that hands one in twice (a dev launch injects its
                // canned account beside the copy the core stored for it) gets the later config,
                // which holds what was chosen since, in the first one's place.
                let at = accounts
                    .iter()
                    .position(|account: &BoxedAccount| account.id.as_str() == id);
                if at.is_some() {
                    log::warn!("boot: an account was stored twice; the later copy is kept");
                }
                accounts.retain(|account| !opened_by(account.id.as_str(), &id));
                let at = at.unwrap_or(accounts.len());
                // Listed after the account whose sign-in opens them.
                let listed = std::iter::once(account).chain(registry.shared_placeholders(&id));
                accounts.splice(at..at, listed);
            }
            Err(err) => {
                log::warn!(
                    "boot: stored account {} of {} could not be read and was left out: {}",
                    position + 1,
                    configs.len(),
                    skip_reason(&err),
                );
                account_errors.push(err.to_string());
            }
        }
    }
    log::info!(
        "boot: prepared and registered {} account(s) before any dial",
        accounts.len(),
    );
    Prepared {
        accounts,
        account_errors,
    }
}

/// Registers the account the host stored as `config_toml` and answers with its placeholder;
/// `None` for one another core of this process has erased since the host read it.
///
/// What the host read may be behind what this process has stored since, so an account another core
/// has is taken from that core, with its sign-in; and one no core has any more from the last
/// document stored for it. Under the account's write lock, so nothing is stored for it in between.
fn open_stored(
    registry: &SharedRegistry,
    sink: &Arc<dyn TokenSink>,
    config_toml: &str,
    shared: &mut HashSet<AccountId>,
) -> Result<Option<BoxedAccount>, MailcalError> {
    let read = StoredConfig::parse(config_toml)?;
    let id = read.id().clone();
    let (mut held, mut removed) = (false, false);
    let opened = registry.accounts().writing(id.as_str(), || {
        let documents = registry.accounts().documents();
        let newest = documents.newest(config_toml);
        let unseen = documents.read(id.as_str(), config_toml);
        if shared.contains(&id) {
            return Ok(None);
        }
        if let Some((stored, sign_in)) = registry.held_by_another_core(id.as_str()) {
            let live = open(&id, &stored, sink, Some(sign_in))?;
            registry.share(id.as_str(), live);
            shared.insert(id.clone());
            held = true;
            return Ok(Some(placeholder(id.clone(), &stored)));
        }
        if unseen {
            documents.overtaken(id.as_str(), config_toml);
        }
        let Some(newest) = newest else {
            removed = true;
            return Ok(None);
        };
        let config = if newest == config_toml {
            read
        } else {
            StoredConfig::parse(&newest)?
        };
        let prepared = config.prepare(sink, None)?;
        registry.register_stored(id.as_str(), prepared.opened);
        Ok(Some(prepared.account))
    });
    if held {
        log::info!("boot: an account is shared with a sync that is still running");
    }
    if removed {
        log::info!("boot: an account removed since the accounts were read was left out");
    }
    opened
}
