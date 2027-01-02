//! The accounts whose stored sign-in their server refused, each asked to sign in again.
//!
//! The provider refused the grant, or a server what it brings, so often that the person is asked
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
use mailcal_account::GrantStanding;

use crate::{AccountGrant, App, GrantRefusals, Surface};

/// The grant the account of an id signs in with, as it stands now: its own, or for a shared store
/// that of the account that opens it. `None` for one that signs in with a secret nothing renews.
type GrantOf = Arc<dyn Fn(&str) -> Option<AccountGrant> + Send + Sync>;

/// What a pass learned of its account ([`reachability`](crate::sync_account::reachability),
/// [`pass_verdict`](crate::sync_account::pass_verdict)).
#[derive(Debug, Clone, Copy)]
pub(crate) struct PassVerdict {
    /// Whether it reached the server; `None` when it met nothing that says so.
    pub(crate) reachable: Option<bool>,
    /// Whether the sign-in was refused with nothing else working (`Some(true)`), worked with
    /// nothing refused (`Some(false)`), or neither.
    pub(crate) expired: Option<bool>,
    /// Whether the server took the sign-in for anything the pass asked.
    pub(crate) accepted: bool,
}

/// The state behind [`App::note_signin_expired`].
#[derive(Default)]
pub(crate) struct Expired {
    accounts: BTreeSet<String>,
    /// The accounts whose own server refused what their grant last brought, asked about or not.
    /// Not the ones that only share that grant: their server may well take it.
    refused_by_server: BTreeSet<String>,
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
    /// app's preferences from here on. `grant_of` answers the grant an account signs in with, or
    /// `None` for a password.
    pub fn count_refusals_in(
        &self,
        refusals: Arc<GrantRefusals>,
        grant_of: impl Fn(&str) -> Option<AccountGrant> + Send + Sync + 'static,
    ) {
        refusals.keep_in(self.prefs.clone());
        self.expired().grants = Some((refusals, Arc::new(grant_of)));
    }

    /// Whether the person is asked to sign in to `account` again, from the refusals counted so
    /// far. When they are not, the account waits to connect like any it cannot reach.
    #[must_use]
    pub fn asks_to_sign_in(&self, account: &AccountId) -> bool {
        self.grants()
            .is_none_or(|(refusals, grant_of)| refusals.ask(grant_of(account.as_str()).as_ref()))
    }

    /// Notes that a server refused what `account` signs in with, and answers whether the person is
    /// asked to sign in again. Called once for each dial or pass that says so.
    pub fn note_server_refusal(&self, account: &AccountId) -> bool {
        self.grants().is_none_or(|(refusals, grant_of)| {
            let grant = grant_of(account.as_str());
            if grant.is_some() {
                let mut expired = self.expired();
                expired
                    .refused_by_server
                    .insert(account.as_str().to_owned());
            }
            refusals.refused_by_a_server(grant.as_ref())
        })
    }

    /// Whether the server of `account` refused the last access token its grant brought, so that
    /// only connecting it again says whether it still does.
    pub fn refused_by_its_server(&self, account: &AccountId) -> bool {
        self.expired().refused_by_server.contains(account.as_str())
    }

    /// Whether the grant `account` signs in with brings no access token now, or its server refuses
    /// what it brings, so that nothing sent now would get through.
    pub(crate) fn waits_for_its_grant(&self, account: &AccountId) -> bool {
        self.refused_by_its_server(account)
            || self.grants().is_some_and(|(_, grant_of)| {
                grant_of(account.as_str())
                    .is_some_and(|grant| grant.standing != GrantStanding::Renews)
            })
    }

    /// Notes that the grant of `account` was renewed after all: nobody it signs in is asked to
    /// sign in again any more. Whether anybody was.
    pub fn note_grant_renewed(&self, account: &AccountId) -> bool {
        let Some((refusals, grant_of)) = self.grants() else {
            return false;
        };
        // A server may still refuse what the grant brings, often enough to ask about.
        if grant_of(account.as_str()).is_some_and(|grant| refusals.ask(Some(&grant))) {
            return false;
        }
        let mut asked = false;
        for waiting in self.signin_expired_accounts() {
            if grant_of(&waiting).is_some_and(|grant| grant.account == account.as_str()) {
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

    /// What a pass that began at `seen` says of `account`, once what its server made of the sign-in
    /// is counted: of a refused one, that the account was reached and its sign-in refused, or, when
    /// nobody is to be asked about that, that it could not be reached.
    pub(crate) fn judge_pass(
        &self,
        account: &AccountId,
        seen: SignInsSeen,
        pass: PassVerdict,
    ) -> PassVerdict {
        if self.signed_in_since(account, seen) {
            return pass;
        }
        if pass.accepted
            && let Some((refusals, grant_of)) = self.grants()
            && let Some(grant) = grant_of(account.as_str())
        {
            refusals.forget(&grant.account);
            self.expired().refused_by_server.remove(account.as_str());
        }
        if pass.expired == Some(true) && !self.note_server_refusal(account) {
            // Removed or signed in again as it was counted: the count is about neither.
            if self.signed_in_since(account, seen) {
                self.forget_refusals(account);
            }
            return PassVerdict {
                reachable: Some(false),
                expired: None,
                ..pass
            };
        }
        pass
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
        self.forget_refusals(account);
        let cleared = {
            let mut expired = self.expired();
            expired.renewals += 1;
            let renewal = expired.renewals;
            expired.renewed.insert(account.as_str().to_owned(), renewal);
            expired.accounts.remove(account.as_str())
        };
        self.signin_works_again(cleared);
    }

    fn forget_refusals(&self, account: &AccountId) {
        if let Some((refusals, _)) = self.grants() {
            refusals.forget(account.as_str());
        }
        self.expired().refused_by_server.remove(account.as_str());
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
