//! Whose grant an account signs in with, and what comes of one the provider refused
//! (`docs/provider-oauth.md` rule 12).

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use engine_api::AccountId;
use mailcal_account::{RefusedGrant, SignInNumber};
use mailcal_app::GrantRefusals;

use super::{AccountRegistry, opened::SignIn};
use crate::ConnectedAccount;

/// What became of an account's grant while no dial and no sync was there to say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GrantNews {
    /// It was refused often enough: the person is to sign in again.
    Over,
    /// It was renewed after a refusal.
    Renewed,
}

/// What has the app act on a [`GrantNews`] of an account: set once the app exists.
type OnNews = Box<dyn Fn(String, GrantNews) + Send + Sync>;

/// The refusals counted for each grant, and who hears what comes of them.
#[derive(Default)]
pub(crate) struct Grants {
    refusals: OnceLock<Arc<GrantRefusals>>,
    on_news: OnceLock<OnNews>,
    /// The accounts whose grant was renewed while they were being dialled.
    renewed_mid_dial: Mutex<HashSet<String>>,
    /// The accounts whose server refuses what their grant brings, each to be dialled again later.
    dialled_later: Mutex<HashSet<String>>,
}

impl std::fmt::Debug for Grants {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Grants").finish_non_exhaustive()
    }
}

impl AccountRegistry {
    /// Counts refusals in `refusals`. Called before anything is dialled; the first call wins.
    pub(crate) fn count_refusals_in(&self, refusals: GrantRefusals) {
        let _ = self.grants.refusals.set(Arc::new(refusals));
    }

    /// The refusals counted for each grant: in memory only, where no boot said otherwise.
    pub(crate) fn refusals(&self) -> &Arc<GrantRefusals> {
        self.grants.refusals.get_or_init(Arc::default)
    }

    /// Installs what acts on the news of a grant. The first call wins.
    pub(crate) fn on_grant_news(&self, on_news: OnNews) {
        let _ = self.grants.on_news.set(on_news);
    }

    /// The accounts whose grant was renewed while they were being dialled.
    pub(crate) fn renewed_mid_dial(&self) -> MutexGuard<'_, HashSet<String>> {
        lock(&self.grants.renewed_mid_dial)
    }

    /// The accounts to be dialled again later because their server refuses what their grant brings.
    pub(crate) fn dialled_later(&self) -> MutexGuard<'_, HashSet<String>> {
        lock(&self.grants.dialled_later)
    }

    /// The account whose grant `id` signs in with: its own, or for a shared store its parent's.
    /// `None` for one that signs in with a password or another stored secret.
    pub(crate) fn grant_of(&self, id: &str) -> Option<String> {
        let own = self.entries().get(id).map(ConnectedAccount::has_grant);
        let (owner, has_grant) = match own {
            Some(has_grant) => (id.to_owned(), has_grant),
            None => {
                let parent = self.shared_parent(id)?.0;
                let has_grant = self.entries().get(&parent)?.has_grant();
                (parent, has_grant)
            }
        };
        has_grant.then_some(owner)
    }

    /// Counts that a server refused the sign-in of `id`, and answers whether the person is to be
    /// asked to sign in again.
    pub(crate) fn note_server_refusal(&self, id: &str) -> bool {
        self.refusals()
            .refused_by_a_server(self.grant_of(id).as_deref())
    }

    /// Counts a refusal of `account`'s grant. Only the sign-in the account has is counted: one
    /// being tried is a person's to hear about now, and what becomes of one it no longer has says
    /// nothing about the one it has.
    pub(crate) fn note_grant_refused(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
    ) -> RefusedGrant {
        if !self.signs_in_with(account, sign_in) {
            return RefusedGrant::NOW;
        }
        let refused = self.refusals().refused(account.as_str());
        // Removed or signed in again as it was counted: the count is about neither.
        if !self.signs_in_with(account, sign_in) {
            self.refusals().forget(account.as_str());
            return RefusedGrant::NOW;
        }
        if refused.ask {
            self.tell(account, GrantNews::Over);
        }
        refused
    }

    /// Has the person asked to sign in to `account` again, as was decided when `sign_in` was last
    /// refused.
    pub(crate) fn note_sign_in_needed(&self, account: &AccountId, sign_in: SignInNumber) {
        if self.signs_in_with(account, sign_in) {
            self.tell(account, GrantNews::Over);
        }
    }

    /// Forgets the refusals of `account`'s grant, which was renewed, and has the account brought
    /// back when there were any. `was_refused` is what the renewing source had seen itself.
    pub(crate) fn note_grant_renewed(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        was_refused: bool,
    ) {
        if !self.signs_in_with(account, sign_in) {
            return;
        }
        let counted = self.refusals().renewed(account.as_str());
        if !(counted || was_refused) {
            return;
        }
        log::info!(
            "oauth: [{}] the sign-in could not be renewed for a while, and now it is",
            mailcal_account::account_log_handle(account.as_str())
        );
        self.tell(account, GrantNews::Renewed);
    }

    fn tell(&self, account: &AccountId, news: GrantNews) {
        if let Some(on_news) = self.grants.on_news.get() {
            on_news(account.as_str().to_owned(), news);
        }
    }

    fn signs_in_with(&self, account: &AccountId, sign_in: SignInNumber) -> bool {
        let entries = self.entries();
        entries.sign_ins.get(account.as_str()).map(SignIn::number) == Some(sign_in)
    }
}

/// Locks a set of ids, poisoned or not: each is only ever added and taken out.
fn lock(ids: &Mutex<HashSet<String>>) -> MutexGuard<'_, HashSet<String>> {
    ids.lock().unwrap_or_else(PoisonError::into_inner)
}
