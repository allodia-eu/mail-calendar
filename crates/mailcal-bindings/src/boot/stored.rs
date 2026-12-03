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

use std::sync::Arc;

use engine_api::{AccountId, Provider, TimeZoneId};
use mailcal_account::{CredentialOrigin, GraphTokenSource, TokenSink};
use mailcal_app::Account;

use super::opened_by;
use crate::{
    BoxedAccount, ConnectedAccount, MailcalError, SharedRegistry, account_registry::ConnectFailure,
};

/// Builds one stored account **offline**; its id, identity, and re-connection state derived from
/// the config with no network at all.
///
/// Called for every account in both boot modes, before anything dials: the interactive app lists
/// the placeholder and paints its cached mail immediately, and the headless worker dials it a
/// moment later. The account comes back with empty providers (exactly like a failed dial), ready
/// for the dial to fill in.
///
/// The token source it builds is the account's **only** one, and the entry it returns carries it. A
/// second source over the same refresh token would be two independent refreshers of one credential
/// (the replay a ratcheting server revokes a grant for) which is why the dial reuses this one
/// rather than building its own.
///
/// `origin` says whether this credential came out of the host's store or out of a sign-in that has
/// just replaced it, which decides whether the account's token state may be adopted from another
/// core in this process. See [`CredentialOrigin`]; getting it wrong is silent for an hour and then
/// permanent.
///
/// # Errors
///
/// Returns [`MailcalError`] only if the config cannot be loaded, its id cannot be derived, or its
/// token source cannot be built; all fatal for that one account, which then cannot be listed at
/// all.
pub(crate) fn prepare_stored_account(
    config_toml: &str,
    sink: &Arc<dyn TokenSink>,
    origin: CredentialOrigin,
) -> Result<PreparedAccount, MailcalError> {
    StoredConfig::parse(config_toml)?.prepare(sink, origin)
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
///
/// The split exists because building a token source with [`CredentialOrigin::FreshSignIn`]
/// replaces the process-wide token state for its id, so a caller that may yet refuse the account
/// asks its questions of this first.
pub(crate) struct StoredConfig {
    id: AccountId,
    config: StoredKind,
}

/// What a stored config parsed as. Boxing the wide IMAP config would buy nothing: it lives for one
/// add or boot step and becomes a [`ConnectedAccount`] that is as wide.
#[allow(clippy::large_enum_variant)]
enum StoredKind {
    Microsoft(mailcal_account::MicrosoftConfig),
    Google(mailcal_account::GoogleConfig),
    Jmap(mailcal_account::JmapAccountConfig),
    Imap(mailcal_account::AccountConfig),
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
        let config = if is_microsoft_toml(config_toml) {
            StoredKind::Microsoft(mailcal_account::load_microsoft_str(config_toml).map_err(load)?)
        } else if is_google_toml(config_toml) {
            StoredKind::Google(mailcal_account::load_google_str(config_toml).map_err(load)?)
        } else if is_jmap_toml(config_toml) {
            StoredKind::Jmap(mailcal_account::load_jmap_str(config_toml).map_err(load)?)
        } else {
            StoredKind::Imap(mailcal_account::load_str(config_toml).map_err(load)?)
        };
        let id = match &config {
            StoredKind::Microsoft(config) => config.account_id(),
            StoredKind::Google(config) => config.account_id(),
            StoredKind::Jmap(config) => config.account_id(),
            StoredKind::Imap(config) => config.account_id(),
        }
        .map_err(|err| MailcalError::Engine(err.to_string()))?;
        Ok(Self { id, config })
    }

    /// The id the account is keyed by.
    pub(crate) const fn id(&self) -> &AccountId {
        &self.id
    }

    /// The id the account's own settings derive, whatever id is pinned; `None` when none derives.
    pub(crate) fn derived_account_id(&self) -> Option<AccountId> {
        match &self.config {
            StoredKind::Microsoft(config) => config.derived_account_id().ok(),
            StoredKind::Google(config) => config.derived_account_id().ok(),
            StoredKind::Jmap(config) => config.derived_account_id().ok(),
            StoredKind::Imap(config) => config.derived_account_id().ok(),
        }
    }

    /// Builds the account's one token source and the entry the registry takes.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError`] if the token source cannot be built.
    pub(crate) fn prepare(
        self,
        sink: &Arc<dyn TokenSink>,
        origin: CredentialOrigin,
    ) -> Result<PreparedAccount, MailcalError> {
        let Self { id, config } = self;
        let connected = match config {
            StoredKind::Microsoft(config) => {
                // The shared, self-refreshing token source builds without a live socket.
                let tokens =
                    GraphTokenSource::new(&config, id.clone(), Some(Arc::clone(sink)), origin)
                        .map_err(|err| MailcalError::Connect(err.to_string()))?;
                ConnectedAccount::Microsoft { config, tokens }
            }
            StoredKind::Google(config) => {
                // The provider-neutral token source builds without a live socket.
                let tokens = mailcal_account::google_token_source(
                    &config,
                    id.clone(),
                    Some(Arc::clone(sink)),
                    origin,
                )
                .map_err(|err| MailcalError::Connect(err.to_string()))?;
                ConnectedAccount::Google { config, tokens }
            }
            StoredKind::Jmap(config) => {
                // An OAuth JMAP account's token source builds without a live socket; a
                // stored-secret account has nothing to refresh and gets none.
                let tokens = jmap_tokens(&config, &id, sink, origin)?;
                ConnectedAccount::Jmap {
                    config,
                    tokens,
                    session: crate::jmap_session::JmapSession::default(),
                }
            }
            StoredKind::Imap(config) => {
                // An OAuth IMAP account's token source builds without a live socket; a password
                // account has nothing to refresh and gets none.
                let tokens = imap_tokens(&config, &id, sink, origin)?;
                ConnectedAccount::imap_account(config, tokens)
            }
        };
        Ok(PreparedAccount {
            account: placeholder(id, &connected),
            connected,
        })
    }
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
/// lists, and the [`ConnectedAccount`] entry the registry takes.
pub(crate) struct PreparedAccount {
    pub(crate) account: BoxedAccount,
    pub(crate) connected: ConnectedAccount,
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

/// The shared, self-refreshing token source for an **OAuth** IMAP account, or `None` for a
/// password one (which has nothing to refresh). Built without a live socket.
///
/// The IMAP twin of [`jmap_tokens`], and the same shape for the same reason: both are the
/// standards flow against a discovered server, so both persist the same grant.
///
/// # Errors
///
/// Returns [`MailcalError::Connect`] if the OAuth HTTP client cannot be built; fatal for that
/// account, exactly as it is for a Microsoft one.
pub(super) fn imap_tokens(
    config: &mailcal_account::AccountConfig,
    id: &engine_api::AccountId,
    sink: &Arc<dyn TokenSink>,
    origin: CredentialOrigin,
) -> Result<Option<Arc<GraphTokenSource>>, MailcalError> {
    let Some(grant) = config.oauth.as_ref() else {
        return Ok(None);
    };
    mailcal_account::oauth_token_source(
        grant,
        id.clone(),
        config.username(),
        Some(Arc::clone(sink)),
        origin,
        "imap",
    )
    .map(Some)
    .map_err(|err| MailcalError::Connect(err.to_string()))
}

/// The shared, self-refreshing token source for an **OAuth** JMAP account, or `None` for a
/// stored-secret one (which has nothing to refresh). Built without a live socket.
///
/// # Errors
///
/// Returns [`MailcalError::Connect`] if the OAuth HTTP client cannot be built; fatal for that
/// account, exactly as it is for a Microsoft one.
pub(super) fn jmap_tokens(
    config: &mailcal_account::JmapAccountConfig,
    id: &engine_api::AccountId,
    sink: &Arc<dyn TokenSink>,
    origin: CredentialOrigin,
) -> Result<Option<Arc<GraphTokenSource>>, MailcalError> {
    let Some(grant) = config.oauth.as_ref() else {
        return Ok(None);
    };
    mailcal_account::oauth_token_source(
        grant,
        id.clone(),
        &config.email,
        Some(Arc::clone(sink)),
        origin,
        "jmap",
    )
    .map(Some)
    .map_err(|err| MailcalError::Connect(err.to_string()))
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
    for (position, config_toml) in configs.iter().enumerate() {
        // Stored: a second core in this process may already hold a fresher token for this
        // account than the store does, and it must be adopted rather than raced.
        match prepare_stored_account(config_toml, sink, CredentialOrigin::Stored) {
            Ok(prepared) => {
                let id = prepared.account.id.as_str().to_owned();
                registry.pre_register(id.clone(), prepared.connected);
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
                let listed =
                    std::iter::once(prepared.account).chain(registry.shared_placeholders(&id));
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
