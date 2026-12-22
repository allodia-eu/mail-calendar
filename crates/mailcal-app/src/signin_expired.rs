//! The accounts whose stored sign-in their server refused, each asked to sign in again.
//!
//! The refresh token expired or was revoked, so it no longer mints an access token at all (Google
//! `invalid_grant`, a Microsoft `AADSTS700082`, a withdrawn OAuth JMAP token), or a password is
//! refused. Nothing syncs until the user signs in again. Distinct from the accounts whose grant
//! lacks a *scope*, with the rest of the account working, and from the unreachable ones: the
//! server answered, so an account here is kept **out** of the outage set.
//!
//! A pass can outlive the sign-in it runs on: the account is signed in again while it waits for
//! its server. What it then learns is about the sign-in before, so every verdict says which
//! sign-ins there were when its pass took hold of the accounts ([`SignInsSeen`]).

use std::collections::{BTreeMap, BTreeSet};

use engine_api::{AccountId, Provider};

use crate::{App, Surface};

/// The state behind [`App::note_signin_expired`].
#[derive(Default)]
pub(crate) struct Expired {
    accounts: BTreeSet<String>,
    /// How many sign-ins were replaced or removed.
    renewals: u64,
    /// The renewal each account's last one was.
    renewed: BTreeMap<String, u64>,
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
    /// `pub` because a dead grant is caught at **connect** as often as at sync: the interactive
    /// app dials every account in the background, so a revoked token surfaces in the bindings'
    /// reconnect pass (as a typed `AccountError::SigninRejected`) and never reaches the sync-pass
    /// classifier at all.
    pub fn note_signin_expired_of(&self, account: &AccountId, seen: SignInsSeen) {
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
    /// account's connections are the new sign-in's.
    pub fn clear_signin_expired(&self, account: &AccountId) {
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
