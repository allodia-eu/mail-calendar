//! What a Zoom account's token source reports: a renewed token to store, and a grant Zoom refused.

use std::sync::Arc;

use async_trait::async_trait;
use engine_api::AccountId;
use mailcal_account::{RefusedGrant, Secret, SignInNumber, TokenSink, ZoomConfig};
use mailcal_oauth::GrantedScopes;

use crate::{MailcalError, account_work::AccountWork, credential_store::CredentialWrites};

/// Keeps one Zoom sign-in current in the host's store: Zoom rotates the refresh token on every
/// refresh, and the superseded one no longer works. A grant Zoom refused often enough is stored as
/// ended, so its notice stands across launches until it is renewed or the account is connected
/// again.
///
/// A sign-in the account no longer has writes nothing and says nothing.
pub(crate) struct ZoomSink {
    pub(crate) store: Arc<CredentialWrites>,
    pub(crate) work: Arc<AccountWork>,
    /// Has the notices read again, once Zoom refused the grant.
    pub(crate) notices_moved: Box<dyn Fn() + Send + Sync>,
}

impl ZoomSink {
    /// Changes the grant and stores it, under the account's lock; `false` when the account has
    /// another sign-in, or none, and nothing was done.
    fn change(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        change: impl FnOnce(&mut ZoomConfig),
    ) -> Result<bool, MailcalError> {
        self.store.store(account.as_str(), || {
            let mut grants = self.store.registry().accounts().zoom();
            let grant = grants
                .get_mut(account.as_str())
                .filter(|grant| grant.credential.number() == sign_in)?;
            change(&mut grant.config);
            Some(grant.config.to_toml().map_err(|err| err.to_string()))
        })
    }

    fn is_current(&self, account: &AccountId, sign_in: SignInNumber) -> bool {
        self.store
            .registry()
            .accounts()
            .zoom()
            .get(account.as_str())
            .is_some_and(|grant| grant.credential.number() == sign_in)
    }

    /// Stores whether the grant is `ended` and has the notices read again; nothing when it is
    /// stored so already.
    fn set_ended(&self, account: &AccountId, sign_in: SignInNumber, ended: bool) {
        let stored = self
            .store
            .registry()
            .accounts()
            .zoom()
            .get(account.as_str())
            .map(|grant| grant.config.sign_in_ended);
        if stored == Some(ended) {
            return;
        }
        let mut moved = false;
        let written = self.change(account, sign_in, |config| {
            config.sign_in_ended = ended;
            moved = self
                .work
                .zoom
                .note_ended(account.as_str(), &config.email, ended);
        });
        if let Err(err) = written {
            log::warn!(
                "zoom: [{}] whether this account has to be connected again could not be saved \
                 ({err})",
                mailcal_account::account_log_handle(account.as_str()),
            );
        }
        if moved {
            (self.notices_moved)();
        }
    }
}

#[async_trait]
impl TokenSink for ZoomSink {
    async fn refresh_token_rotated(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        new_refresh_token: &str,
    ) {
        let written = self.change(account, sign_in, |config| {
            config.refresh_token = Secret::new(new_refresh_token.to_owned());
        });
        let handle = mailcal_account::account_log_handle(account.as_str());
        match written {
            Ok(true) => {}
            Ok(false) => log::info!(
                "zoom: [{handle}] Zoom renewed a sign-in this account no longer uses; nothing was \
                 changed",
            ),
            Err(_) if self.store.refused_before(account.as_str()) => {}
            Err(err) => log::error!(
                "zoom: [{handle}] Zoom renewed this account's sign-in, but the new one could not \
                 be saved ({err}). {}; if the app closes before that works, the account has to be \
                 connected again",
                self.store.tried_again(account.as_str()),
            ),
        }
    }

    async fn scopes_granted(
        &self,
        _account: &AccountId,
        _sign_in: SignInNumber,
        _granted: &GrantedScopes,
    ) {
    }

    /// Counted and decided as a mail account's is (`docs/provider-oauth.md` rule 12): the grant is
    /// stored as ended, and its notice raised, only once the person is to be asked.
    async fn sign_in_refused(&self, account: &AccountId, sign_in: SignInNumber) -> RefusedGrant {
        if !self.is_current(account, sign_in) {
            return RefusedGrant::NOW;
        }
        let refusals = self.store.registry().refusals();
        let refused = refusals.refused(account.as_str());
        // Disconnected or connected again as it was counted: the count is about neither.
        if !self.is_current(account, sign_in) {
            refusals.forget(account.as_str());
            return RefusedGrant::NOW;
        }
        if refused.ask {
            self.set_ended(account, sign_in, true);
        }
        refused
    }

    async fn sign_in_renewed(&self, account: &AccountId, sign_in: SignInNumber, _: bool) {
        if self.is_current(account, sign_in) {
            self.store.registry().refusals().renewed(account.as_str());
            self.set_ended(account, sign_in, false);
        }
    }
}
