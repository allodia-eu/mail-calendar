//! The accounts whose stored sign-in their server refused, each asked to sign in again.
//!
//! The refresh token was refused so often that it will not mint an access token again
//! ([`GrantRefusals`]), or a password is refused. Until a grant was refused often enough, the
//! account is one that cannot connect, and nobody is asked anything: every refusal, wherever it was
//! met, passes [`App::asks_to_sign_in`]. Nothing syncs until the user signs in again. Distinct
//! from the accounts whose grant lacks a *scope*, with the rest of the account working, and from
//! the unreachable ones: the server answered, so an account here is kept **out** of the outage
//! set.
//!
//! A pass can outlive the sign-in it runs on: the account is signed in again while it waits for
//! its server. What it then learns is about the sign-in before, so every verdict says which
//! sign-ins there were when its pass took hold of the accounts ([`SignInsSeen`]).

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use engine_api::{AccountId, Provider};

use crate::{App, GrantRefusals, Surface};

/// Which account's grant the account of an id signs in with: its own, or for a shared store that
/// of the account that opens it. `None` for one that signs in with a secret nothing renews.
type GrantOf = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The state behind [`App::note_signin_expired`].
#[derive(Default)]
pub(crate) struct Expired {
    accounts: BTreeSet<String>,
    /// How many sign-ins were replaced or removed.
    renewals: u64,
    /// The renewal each account's last one was.
    renewed: BTreeMap<String, u64>,
    /// The refusals counted for each grant, and whose grant each account uses. Without them every
    /// account counts as one with a password.
    grants: Option<(Arc<GrantRefusals>, GrantOf)>,
}

/// The sign-ins the accounts had at one moment.
#[derive(Debug, Clone, Copy)]
pub struct SignInsSeen(u64);

impl Expired {
    fn renewed_since(&self, account: &AccountId, seen: SignInsSeen) -> bool {
        self.renewed
            .get(account.as_str())
            .is_some_and(|&at| at > seen.0)
    }
}

impl<P: Provider> App<P> {
    /// Has the refusals of a grant decide who is asked to sign in again, and keeps them in this
    /// app's preferences from here on. `grant_of` names the account whose grant an account signs
    /// in with, or `None` for a password.
    pub fn count_refusals_in(
        &self,
        refusals: Arc<GrantRefusals>,
        grant_of: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) {
        refusals.keep_in(self.prefs.clone());
        self.expired().grants = Some((refusals, Arc::new(grant_of)));
    }

    /// Whether the person is asked to sign in to `account` again now that a server refused its
    /// sign-in. When they are not, the account waits to connect like any it cannot reach.
    #[must_use]
    pub fn asks_to_sign_in(&self, account: &AccountId) -> bool {
        self.grants()
            .is_none_or(|(refusals, grant_of)| refusals.ask(grant_of(account.as_str()).as_deref()))
    }

    /// Whether the grant `account` signs in with was refused and not renewed since, so that
    /// nothing sent now would get through.
    pub(crate) fn waits_for_its_grant(&self, account: &AccountId) -> bool {
        self.grants().is_some_and(|(refusals, grant_of)| {
            grant_of(account.as_str()).is_some_and(|grant| refusals.any(&grant))
        })
    }

    /// Notes that the grant of `account` was renewed after all: nobody it signs in is asked to
    /// sign in again any more. Whether anybody was.
    pub fn note_grant_renewed(&self, account: &AccountId) -> bool {
        let Some((_, grant_of)) = self.grants() else {
            return false;
        };
        let mut asked = false;
        for waiting in self.signin_expired_accounts() {
            if grant_of(&waiting).as_deref() == Some(account.as_str()) {
                let cleared = self.expired().accounts.remove(&waiting);
                asked |= cleared;
                self.signin_works_again(cleared);
            }
        }
        asked
    }

    /// Whether `account` has connections, rather than waiting for its first dial to succeed.
    pub async fn is_dialled(&self, account: &AccountId) -> bool {
        self.account_handle(account)
            .await
            .is_some_and(|account| account.dialled)
    }

    /// Taken out from under the lock, since `grant_of` takes the host's own.
    fn grants(&self) -> Option<(Arc<GrantRefusals>, GrantOf)> {
        self.expired().grants.clone()
    }

    /// What a pass that met a refusal says of `account`: that it was reached and its sign-in
    /// refused, or, when nobody is to be asked about that, that it could not be reached.
    pub(crate) fn judge_refusal(
        &self,
        account: &AccountId,
        reachable: Option<bool>,
        expired: Option<bool>,
    ) -> (Option<bool>, Option<bool>) {
        if expired == Some(true) && !self.asks_to_sign_in(account) {
            (Some(false), None)
        } else {
            (reachable, expired)
        }
    }

    /// The sign-ins there are now, to judge later what a pass learned. Taken before the pass takes
    /// hold of the accounts.
    pub fn sign_ins_seen(&self) -> SignInsSeen {
        SignInsSeen(self.expired().renewals)
    }

    /// Whether `account` was signed in again, or removed, since `seen`.
    pub fn signed_in_since(&self, account: &AccountId, seen: SignInsSeen) -> bool {
        self.expired().renewed_since(account, seen)
    }

    /// Raises the prompt to sign in to `account` again. Signals [`Surface::Connectivity`] only on
    /// the first raise, and logs the cause and count, never the address, so a support log shows
    /// why the prompt appeared.
    pub fn note_signin_expired(&self, account: &AccountId) {
        self.note_signin_expired_of(account, self.sign_ins_seen());
    }

    /// [`Self::note_signin_expired`] for a refusal of the sign-in `account` had at `seen`: nothing
    /// when it was signed in again since.
    ///
    /// Nothing either for a grant that has not been refused often enough
    /// ([`Self::asks_to_sign_in`]): the account is one that cannot connect.
    ///
    /// `pub` because a dead grant is caught at **connect** as often as at sync: the interactive
    /// app dials every account in the background, so a revoked token surfaces in the bindings'
    /// reconnect pass (as a typed `AccountError::SigninRejected`) and never reaches the sync-pass
    /// classifier at all.
    pub fn note_signin_expired_of(&self, account: &AccountId, seen: SignInsSeen) {
        if !self.asks_to_sign_in(account) {
            if !self.signed_in_since(account, seen) {
                self.set_account_reachable(account, false);
            }
            return;
        }
        let raised = {
            let mut expired = self.expired();
            if expired.renewed_since(account, seen) {
                return;
            }
            let raised = expired.accounts.insert(account.as_str().to_owned());
            raised.then(|| expired.accounts.len())
        };
        if let Some(count) = raised {
            log::warn!(
                "mail: an account's stored sign-in was refused by its server (expired, revoked, or \
                 no longer accepted); raising the reconnect prompt; {count} account(s) now \
                 awaiting a fresh sign-in",
            );
            self.observer.surface_changed(Surface::Connectivity);
            self.observer.signin_refused(account);
        }
    }

    /// Notes that `account` has a new sign-in that works, or is gone: its prompt goes, and what a
    /// pass still running on the sign-in before learns is about that one. Called once the
    /// account's connections are the new sign-in's. The refusals counted for the sign-in before go
    /// with it.
    pub fn clear_signin_expired(&self, account: &AccountId) {
        if let Some((refusals, _)) = self.grants() {
            refusals.forget(account.as_str());
        }
        let cleared = {
            let mut expired = self.expired();
            expired.renewals += 1;
            let renewal = expired.renewals;
            expired.renewed.insert(account.as_str().to_owned(), renewal);
            expired.accounts.remove(account.as_str())
        };
        self.signin_works_again(cleared);
    }

    /// Applies one sync pass's expired-sign-in verdict: raise the prompt, clear it, or: for the
    /// `None` the pass reports when it proved nothing either way (every scope busy, or only
    /// transport failures); leave it exactly as it was. `seen` is what the pass took hold of the
    /// account with.
    pub(crate) fn apply_signin_expired(
        &self,
        account: &AccountId,
        seen: SignInsSeen,
        expired: Option<bool>,
    ) {
        match expired {
            Some(true) => self.note_signin_expired_of(account, seen),
            Some(false) => {
                let cleared = {
                    let mut expired = self.expired();
                    !expired.renewed_since(account, seen)
                        && expired.accounts.remove(account.as_str())
                };
                self.signin_works_again(cleared);
            }
            None => {}
        }
    }

    pub(crate) fn signin_expired_accounts(&self) -> Vec<String> {
        self.expired().accounts.iter().cloned().collect()
    }

    /// Signals [`Surface::Connectivity`] when a prompt was `cleared`, logging the recovery so the
    /// support trail shows it lifting.
    fn signin_works_again(&self, cleared: bool) {
        if cleared {
            log::info!("mail: an account's sign-in works again; clearing its reconnect prompt");
            self.observer.surface_changed(Surface::Connectivity);
        }
    }

    fn expired(&self) -> std::sync::MutexGuard<'_, Expired> {
        self.signin_expired
            .lock()
            .expect("signin-expired mutex poisoned")
    }
}
