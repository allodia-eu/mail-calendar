//! The account registry: the binding layer's record of how to re-open every connected account,
//! and the one gate every dial has to pass through.
//!
//! # Why this is a type and not a `HashMap`
//!
//! An `Arc<Mutex<HashMap<String, ConnectedAccount>>>` behind an alias puts `lock().insert(…)`
//! within reach of every module in the crate, and each one then holds its own opinion about *when*
//! an account becomes findable. Two ways of getting that wrong cost a grant, and nothing in an open
//! map can tell a reader which callers have avoided them:
//!
//! - Connecting before registering leaves the first rotation of a newly added account with no entry
//!   to land in, so it is dropped, and a provider that treats a replayed refresh token as theft
//!   revokes the whole grant.
//! - Re-inserting the config a connect parsed puts a token that a rotation has already replaced
//!   back over the good one.
//!
//! So:
//!
//! - **[`AccountRegistry::pre_register`] is the only way in.** There is no `insert`, no `get_mut`,
//!   and no way to reach the map.
//! - **It hands back a [`Registered`] token, and [`AccountDial`] can only be obtained from the
//!   registry.** So "the account is registered before anything dials it" is not a rule a reader has
//!   to know: an unregistered account has no dial to run.
//! - **Nothing writes a whole entry after a connect.** Keeping it takes the pre-registered entry as
//!   it is by then; token rotation can update only its grant.
//!
//! # What cores of one process share
//!
//! What is stored of an account is one entry, whichever core of the process changes it
//! ([`stored_accounts`]). A registry is one core's: its view of those entries, with the token
//! source and the connections it opened for each ([`opened::Live`]).
//!
//! # The store gets what the registry holds, never what the caller passed in
//!
//! `CredentialWrites` takes an account's id and serialises its entry as it stores it. A connect
//! refreshes, a refresh can rotate, and a rotation advances the entry through the token sink; a
//! string a caller had parsed before any of that would put the *superseded* refresh token back,
//! which on a replay-detecting server is worse than never having written anything.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

use mailcal_account::{AccountConfig, GraphTokenSource, ImapConnections, Secret};

/// One IMAP account's config, connections and (for an OAuth account) token source, as a watch
/// needs them.
pub(crate) type ImapEntry = (
    AccountConfig,
    Arc<ImapConnections>,
    Option<Arc<GraphTokenSource>>,
);

use crate::{AccountProvider, ConnectedAccount};

mod affiliation;
mod answers;
mod calendar_users;
mod credentials;
mod dav_fresh;
mod dav_starts;
mod dial;
mod dial_parts;
mod dial_run;
mod documents;
mod endpoints;
pub(crate) mod grants;
mod links;
mod merged;
mod nextcloud;
mod opened;
mod registered;
mod set_up;
mod shared;
mod sign_in;
mod stored_accounts;
mod uses;
mod widened;

pub(crate) use dial::{AccountDial, ConnectFailure, MAX_CONCURRENT_DIALS, dial_all};
pub(crate) use documents::{Documents, Offer, Offering, Owed};
pub(crate) use nextcloud::issued as nextcloud_issued;
pub(crate) use opened::{Live, OpenedAccount, SignIn};
pub(crate) use registered::{Answered, Gone, Registered};
pub(crate) use sign_in::SignInConfig;
#[cfg(test)]
pub(crate) use stored_accounts::holds_an_account_lock;
pub(crate) use stored_accounts::{StoredAccounts, ZoomGrant};
pub(crate) use uses::{Toggle, UseChange};

/// An account's config as the host's store takes it, or why it could not be encoded.
pub(crate) type Encoded = Result<String, String>;

/// Every connected account's re-connection state, keyed by account id, and the gate that makes
/// "registered before dialed" a property of the code rather than a rule in a document.
///
/// See the module header for what the open `HashMap` this replaced cost.
#[derive(Debug, Default)]
pub(crate) struct AccountRegistry {
    /// What is stored of each account, which every core over the same data directory shares.
    accounts: Arc<StoredAccounts>,
    /// What this core opened for each account it uses.
    live: Mutex<HashMap<String, Live>>,
    /// What each account's calendar server said it schedules as: `None` while it is being asked.
    calendar_users: Mutex<HashMap<String, Option<Vec<String>>>>,
    /// The issuer each password account's provider names for it in its own autoconfig, once the
    /// sign-in options have looked, so starting the sign-in does not look again.
    sign_in_issuers: Mutex<HashMap<String, Option<String>>>,
    /// Each sign-in just completed, beside its refresh token, until an account is opened with it
    /// (`sign_in.rs`).
    issued: Mutex<Vec<(mailcal_account::Secret, mailcal_account::SignInCredential)>>,
    /// Where each account's learned DAV principals are kept, once the boot has said
    /// (`dav_starts.rs`); `None` for a boot with nothing to keep them in.
    dav_starts: Mutex<Option<mailcal_account::DavStartsFile>>,
    /// When each standards account's calendar and contacts last connected (`dav_fresh.rs`).
    dav_dialled: Mutex<HashMap<String, std::time::Instant>>,
    /// The accounts a refresh's wider grant opened a use for (`widened.rs`).
    widened: widened::Widened,
    /// The refusals counted for each grant (`grants.rs`).
    grants: grants::Grants,
    /// Whether every Gmail account here names the drafted-reply keyword (`docs/ai.md` rule 25).
    gmail_naming: mailcal_account::GmailKeywordNaming,
}

impl AccountRegistry {
    /// An empty registry over accounts no other core has.
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// An empty registry over the accounts of a data directory.
    pub(crate) fn over(accounts: Arc<StoredAccounts>) -> Arc<Self> {
        Arc::new(Self {
            accounts,
            ..Self::default()
        })
    }

    /// Has this registry let go of what this core opened once the answer is dropped.
    ///
    /// A token source reports to a sink that writes what this registry holds, so the two keep each
    /// other: without this, a core that is gone would hold its accounts for the process's life. A
    /// refresh still under way holds its own source and is stored all the same.
    pub(crate) fn in_use(self: &Arc<Self>) -> InUse {
        InUse(Arc::clone(self))
    }

    /// What this registry shares with the other cores of its data directory.
    pub(crate) const fn accounts(&self) -> &Arc<StoredAccounts> {
        &self.accounts
    }

    fn entries(&self) -> stored_accounts::MemoryGuard<'_, stored_accounts::Entries> {
        self.accounts.entries()
    }

    /// Taken after [`Self::entries`] wherever both are.
    fn live(&self) -> MutexGuard<'_, HashMap<String, Live>> {
        self.live.lock().expect("opened accounts mutex poisoned")
    }

    /// How to dial `id`, or `None` if it is not registered.
    ///
    /// **The only constructor of an [`AccountDial`].** That is the enforcement: every path that
    /// opens a socket for an account (boot, reconnect, add, re-auth) must come through here, so
    /// an account that has not been registered cannot be dialed, and the ordering the token sink
    /// depends on cannot be got wrong by a new caller who has not read the header above.
    ///
    /// The dial is a *snapshot* (configs cloned, token sources `Arc`-shared) so the caller holds no
    /// lock across the network round trip.
    ///
    /// `None` as well for an account another core has signed in again since this one opened it.
    pub(crate) fn dial(&self, id: &str) -> Option<AccountDial> {
        let own = self
            .dial_own(id)
            .map(|dial| dial.named_by(&self.gmail_naming));
        own.or_else(|| self.dial_shared(id))
    }

    fn dial_own(&self, id: &str) -> Option<AccountDial> {
        let entries = self.entries();
        let live = self.live();
        let (entry, live) = (entries.get(id)?, live.get(id)?);
        live.opens(entries.sign_ins.get(id)?)
            .then(|| AccountDial::of(entry, live))?
    }

    /// Whether the Gmail accounts this registry dials name the drafted-reply keyword.
    pub(crate) const fn gmail_keyword_naming(&self) -> &mailcal_account::GmailKeywordNaming {
        &self.gmail_naming
    }

    /// What `id` stores beside its kind's own section, or `None` if it is not registered.
    pub(crate) fn shape(&self, id: &str) -> Option<mailcal_account::AccountShape> {
        self.entries().get(id).map(|entry| entry.shape().clone())
    }

    /// What signing `id` in again at Microsoft or Google needs, or `None` if it is not registered
    /// or signs in elsewhere.
    pub(crate) fn oauth_account(
        &self,
        id: &str,
    ) -> Option<crate::app_accounts_consent::OAuthAccount> {
        self.entries()
            .get(id)
            .and_then(crate::app_accounts_consent::OAuthAccount::of)
    }

    /// Whether `id` is still registered, asked after a slow dial, in case the user removed the
    /// account while it ran.
    pub(crate) fn contains(&self, id: &str) -> bool {
        let own = self.entries().contains_key(id) && self.live().contains_key(id);
        own || self.shared_parent(id).is_some()
    }

    /// The provider family of `id` (`imap` / `graph` / `google` / `jmap`), safe for a diagnostic
    /// log because it names only the protocol.
    pub(crate) fn account_type(&self, id: &str) -> &'static str {
        self.entries()
            .get(id)
            .map_or("unknown", ConnectedAccount::account_type)
    }

    /// Which kind of sign-in `id` was connected with, for the host's reconnect prompt.
    pub(crate) fn provider(&self, id: &str) -> Option<AccountProvider> {
        self.entries().get(id).map(ConnectedAccount::provider)
    }

    /// Every account's `(id, protocol)`, for the analytics account mix. The ids stay on this side
    /// of the boundary: an id embeds an address.
    pub(crate) fn protocols(&self) -> std::collections::BTreeMap<String, mailcal_app::Protocol> {
        self.entries()
            .iter()
            .map(|(id, account)| (id.clone(), account.protocol()))
            .collect()
    }

    /// `id`'s IMAP config, connections and (for an OAuth account) token source, or `None` for an
    /// account with no mail over IMAP: the filter a standing `IDLE` watch needs, since Graph and
    /// Google poll instead.
    pub(crate) fn imap(&self, id: &str) -> Option<ImapEntry> {
        let entries = self.entries();
        let live = self.live();
        let live = live
            .get(id)
            .filter(|live| entries.sign_ins.get(id).is_some_and(|now| live.opens(now)))?;
        let config = entries.get(id)?.imap_mail()?;
        Some((
            config.clone(),
            Arc::clone(live.connections.as_ref()?),
            live.tokens.clone(),
        ))
    }

    /// Drops every IMAP account's resting connections, for a device that has just come back
    /// online: the sockets from before look open and are not, and finding that out one call at a
    /// time costs a failed call each.
    pub(crate) fn invalidate_imap_connections(&self) {
        for connections in self
            .live()
            .values()
            .filter_map(|live| live.connections.as_ref())
        {
            connections.invalidate();
        }
    }

    /// `id`'s registered JMAP config, cloned: the precondition the JMAP re-authentication path
    /// checks before it spends an authorization code, and the source of the persisted grant it
    /// rebuilds its authorization URL from.
    ///
    /// `Err` names which of the two reasons applies, because a host shows them differently: an
    /// account of another family has no JMAP sign-in to re-run at all, while an unknown id means
    /// the user removed it while the browser was open.
    pub(crate) fn jmap_config(
        &self,
        id: &str,
    ) -> Result<mailcal_account::JmapAccountConfig, JmapLookup> {
        match self.entries().get(id) {
            Some(ConnectedAccount::Jmap { config, .. }) => Ok(config.clone()),
            Some(_) => Err(JmapLookup::NotJmap),
            None => Err(JmapLookup::Unknown),
        }
    }

    /// Re-serializes a password or pasted-secret account with `secret`, without changing the
    /// registered entry. The caller dials this candidate first and only commits it after the
    /// server accepts it, so a typo cannot replace the credential the user is trying to repair.
    pub(crate) fn replacement_secret_toml(&self, id: &str, secret: &str) -> Result<String, String> {
        if secret.is_empty() {
            return Err("the replacement credential is empty".to_owned());
        }
        match self.entries().get(id) {
            // An OAuth IMAP account is repaired by signing in again, not by a typed secret:
            // `with_password` would be a silent no-op, so refuse plainly instead.
            Some(ConnectedAccount::Imap { config, .. }) if config.is_oauth() => {
                Err("this account must be repaired through browser sign-in".to_owned())
            }
            Some(ConnectedAccount::Imap { config, .. }) => config
                .with_password(secret)
                .to_toml()
                .map_err(|error| error.to_string()),
            Some(ConnectedAccount::Jmap { config, .. }) if !config.is_oauth() => {
                let mut updated = config.clone();
                updated.password = Some(Secret::new(secret.to_owned()));
                // New setup credentials use the username-bearing field, which can negotiate
                // Basic or Bearer. Replacing a legacy bearer-only token migrates it there.
                updated.token = None;
                updated.to_toml().map_err(|error| error.to_string())
            }
            Some(ConnectedAccount::Jmap { .. }) => {
                Err("this JMAP account must be repaired through browser sign-in".to_owned())
            }
            Some(ConnectedAccount::Microsoft { .. } | ConnectedAccount::Google { .. }) => {
                Err("this account must be repaired through browser sign-in".to_owned())
            }
            None => Err("no such account".to_owned()),
        }
    }

    /// Every account's config, re-serialized, keyed by account id.
    ///
    /// Out of the registry rather than out of the host's stored strings: a connect refreshes and a
    /// refresh can rotate, so the caller's original string is the *superseded* one. An account
    /// whose config will not serialize is left out and named, because a silent gap here is an
    /// account that stops syncing with nothing to read about why.
    #[cfg(feature = "allodia-license")]
    pub(crate) fn stored_configs(&self) -> std::collections::BTreeMap<String, String> {
        let entries = self.entries();
        let mut configs = std::collections::BTreeMap::new();
        for (id, entry) in entries.iter() {
            match entry.to_toml() {
                Ok(toml) => {
                    configs.insert(id.clone(), toml);
                }
                Err(error) => log::warn!(
                    "credentials: [{}] this account's config could not be re-serialized; {error}",
                    mailcal_account::account_log_handle(id),
                ),
            }
        }
        configs
    }
}

/// A core that is using its registry; see [`AccountRegistry::in_use`].
#[must_use]
pub(crate) struct InUse(Arc<AccountRegistry>);

impl Drop for InUse {
    fn drop(&mut self) {
        let opened = std::mem::take(&mut *self.0.live());
        // Outside the lock: a token source may be the last to hold what it reports to.
        drop(opened);
    }
}

/// Why [`AccountRegistry::jmap_config`] found no JMAP account.
#[derive(Debug)]
pub(crate) enum JmapLookup {
    /// The account exists but is not a JMAP one, so it has no JMAP sign-in to re-run.
    NotJmap,
    /// No such account; removed while the browser was open.
    Unknown,
}

#[cfg(test)]
#[path = "account_registry/test_support.rs"]
mod test_support;
#[cfg(test)]
#[path = "account_registry/tests.rs"]
mod tests;
