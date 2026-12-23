//! The shared [`TokenSink`] every OAuth account's token refresh reports a **rotation** to.
//!
//! One instance serves all three families (Microsoft, Google, and an OAuth JMAP account) keyed by
//! the account id it is handed, so it lives here rather than inside any one provider's module. It
//! sat in `microsoft.rs` until a JMAP rotation started logging itself as
//! `[mailcal_bindings::microsoft]`, which is exactly the sort of thing a support log should not
//! have to be read past.
//!
//! What it does is small and load-bearing: ask the registry to advance the account's stored refresh
//! token, then have the account stored again. A rotation that
//! does not reach that writer leaves the stored credential **behind the server's**, which a
//! replay-detecting authorization server answers by revoking the grant outright: so every path out
//! of here that fails to persist says so in the log.
//!
//! The *mutation* is the registry's ([`AccountRegistry::rotate_refresh_token`]), and the *wording*
//! is this module's. That split is deliberate: the registry is the only holder of the durable half
//! of a credential, and these lines are the only ones a user ever reads about it.
//!
//! # Every line here lands on a user's device, so it says what happened: not how we are built
//!
//! The diagnostic log is a file the user can open and attach to a support request
//! ([`logging.md`](../../../docs/logging.md)), which makes it product surface, not developer
//! scratch. So a line names the account (by its non-identifying handle), what happened to their
//! sign-in, and what it means for them. It does **not** name our registry, our modules, our
//! serialization step, an issue number, or a rule in a design doc.
//!
//! That is not cosmetic, and it is not only about polish. An internal reference is a promise the
//! log cannot keep: it means nothing to the person reading it, it goes stale the moment the code
//! moves, and it invites the reader to conclude the app is talking about itself rather than about
//! their mail. The *reasoning* belongs in the comments right here, next to the code it explains,
//! where it stays true because a compiler and a reviewer are looking at it.

use std::sync::Arc;

use async_trait::async_trait;
use engine_api::AccountId;
use mailcal_account::{RefusedGrant, SignInNumber, TokenSink};
use mailcal_oauth::GrantedScopes;

use crate::{MailcalError, account_registry::Answered, credential_store::CredentialWrites};

/// The bindings' [`TokenSink`]: on a refresh-token rotation it advances the registry entry **and**
/// re-persists the account's config through the host's OS-secure-store writer, so the stored token
/// stays current across launches. One instance serves every OAuth account; **Microsoft, Google, or
/// an OAuth JMAP account**; keyed by the `account` arg; all three re-persist through the one host
/// store. A stored-secret account (IMAP, or a password/token JMAP one) has nothing to rotate and
/// no-ops.
pub(crate) struct BindingTokenSink {
    pub(crate) store: Arc<CredentialWrites>,
}

#[async_trait]
impl TokenSink for BindingTokenSink {
    async fn refresh_token_rotated(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        new_refresh_token: &str,
    ) {
        let handle = mailcal_account::account_log_handle(account.as_str());
        let registry = self.store.registry();
        let family = match registry.rotate_refresh_token(account, sign_in, new_refresh_token) {
            Answered::Changed(family) => family,
            // The account was signed in again while this answer was on its way, or has a password
            // now: the token belongs to a sign-in nobody uses.
            Answered::Superseded => {
                log::info!(
                    "oauth: [{handle}] the server renewed a sign-in this account no longer uses; \
                     nothing was changed",
                );
                return;
            }
            // Every token source is one of a registered account, so the account was removed, or
            // was new and is not being added any more.
            Answered::Unregistered => {
                log::info!(
                    "oauth: [{handle}] the server renewed a sign-in of an account that is not set \
                     up any more; nothing was stored",
                );
                return;
            }
        };
        match self.store.store_sign_in(account.as_str(), sign_in) {
            Ok(false) => log::info!("{}", not_stored_line(&handle, family)),
            Ok(true) => {
                log::info!(
                    "oauth: [{handle}] the {family} server renewed this account's sign-in; the new \
                     one is saved to this device's secure store"
                );
            }
            Err(MailcalError::Config(err)) => log::error!(
                "oauth: [{handle}] the {family} server renewed this account's sign-in, but the new \
                 one could not be prepared for storage ({err}). Mail keeps working until the app is \
                 restarted; after that this account will ask to be signed in again",
            ),
            // Nothing to roll back: the token this replaced is already spent, and the new one is
            // the only one the server will accept: so there is no earlier state to
            // return to and no honest way to fail the refresh. The session keeps
            // working from the token in memory; the *next* launch is the one that
            // breaks, which is why this says what will happen rather than what just
            // did. It is offered to the store again until that takes it, and only once by itself
            // after a person declined it; a store that goes on refusing is reported once.
            Err(_) if self.store.refused_before(account.as_str()) => {}
            Err(err) => log::error!(
                "oauth: [{handle}] the {family} server renewed this account's sign-in, but this \
                 device's secure store refused to save it ({err}). {}; if the app closes before that \
                 works, this account will ask to be signed in again",
                self.store.tried_again(account.as_str()),
            ),
        }
    }

    /// Stores what the provider now grants, when it moved. Losing this write costs less than
    /// losing a rotation: the next refresh names the scopes again, and nothing is spent.
    async fn scopes_granted(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        granted: &GrantedScopes,
    ) {
        let registry = self.store.registry();
        let Some(family) = registry.record_granted_scopes(account, sign_in, granted) else {
            return;
        };
        let handle = mailcal_account::account_log_handle(account.as_str());
        match self.store.store_sign_in(account.as_str(), sign_in) {
            Ok(false) => log::info!("{}", not_stored_line(&handle, family)),
            Ok(true) => log::info!(
                "oauth: [{handle}] the {family} server now grants this account {} permission(s); \
                 saved to this device's secure store",
                granted.as_slice().len(),
            ),
            Err(err) => log::warn!(
                "oauth: [{handle}] the {family} server now grants this account {} permission(s), \
                 but they could not be saved ({err}); the next renewal tries again",
                granted.as_slice().len(),
            ),
        }
        // A use the old grant withheld may be open now; its calendar and contacts are dialled
        // again.
        registry.reopen_widened();
    }

    /// Counts the refusal, and answers what comes of it.
    async fn sign_in_refused(&self, account: &AccountId, sign_in: SignInNumber) -> RefusedGrant {
        self.store.registry().note_grant_refused(account, sign_in)
    }

    /// Has the person asked, in the core this sink reports to.
    async fn sign_in_needed(&self, account: &AccountId, sign_in: SignInNumber) {
        self.store.registry().note_sign_in_needed(account, sign_in);
    }

    /// Forgets the refusals before it, and has the account brought back when there were any.
    async fn sign_in_renewed(&self, account: &AccountId, sign_in: SignInNumber, was_refused: bool) {
        self.store
            .registry()
            .note_grant_renewed(account, sign_in, was_refused);
    }

    /// Stores whether the account is a personal one. Losing this write costs one more question
    /// at the next connect.
    async fn affiliation_found(&self, account: &AccountId, affiliation: &engine_api::Affiliation) {
        let registry = self.store.registry();
        let Some(family) = registry.record_affiliation(account, affiliation) else {
            return;
        };
        let handle = mailcal_account::account_log_handle(account.as_str());
        match self.store.store_account(account.as_str()) {
            // Kept with the account once that is stored itself.
            Ok(false) => {}
            Ok(true) => {
                log::info!("{family}: [{handle}] saved whether the account is a personal one")
            }
            Err(err) => log::warn!(
                "{family}: [{handle}] could not save whether the account is a personal one ({err}); \
                 asking again at the next connect"
            ),
        }
    }
}

/// For a renewal of a sign-in the account does not have (yet): one still being tried is stored with
/// the account once it has connected.
fn not_stored_line(handle: &str, family: &str) -> String {
    format!(
        "oauth: [{handle}] the {family} server renewed a sign-in this account is still being \
         connected with; it is stored once the account has connected",
    )
}

/// Builds the shared [`TokenSink`] over the accounts and the host's one credential store.
pub(crate) fn token_sink(store: &Arc<CredentialWrites>) -> Arc<dyn TokenSink> {
    Arc::new(BindingTokenSink {
        store: Arc::clone(store),
    })
}

#[cfg(test)]
#[path = "token_sink_scope_tests.rs"]
mod scope_tests;

#[cfg(test)]
#[path = "token_sink_affiliation_tests.rs"]
mod affiliation_tests;

#[cfg(test)]
#[path = "token_sink_tests.rs"]
mod token_sink_tests;
