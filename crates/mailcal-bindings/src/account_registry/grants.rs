//! Whose grant an account signs in with, and what comes of one the provider refused
//! (`docs/provider-oauth.md` rule 12).

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak},
    time::Instant,
};

use engine_api::AccountId;
use mailcal_account::{GrantStanding, GraphTokenSource, SignInNumber};
use mailcal_app::{AccountGrant, GrantRefusals};

use super::{
    AccountRegistry,
    opened::{Live, SignIn},
};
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
    /// What each Zoom account of this core renews its sign-in through, held by its meetings.
    zoom: Mutex<HashMap<String, Weak<GraphTokenSource>>>,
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

    /// The grant `id` signs in with: its own, or for a shared store its parent's. `None` for one
    /// that signs in with a password or another stored secret.
    pub(crate) fn grant_of(&self, id: &str) -> Option<AccountGrant> {
        let own = self.entries().get(id).map(ConnectedAccount::has_grant);
        let (owner, has_grant) = match own {
            Some(has_grant) => (id.to_owned(), has_grant),
            None => {
                let parent = self.shared_parent(id)?.0;
                let has_grant = self.entries().get(&parent)?.has_grant();
                (parent, has_grant)
            }
        };
        if !has_grant {
            return None;
        }
        let credential = match self.entries().sign_ins.get(&owner) {
            Some(SignIn::Grant(credential)) => Some(credential.clone()),
            _ => None,
        };
        Some(AccountGrant {
            account: owner,
            standing: credential.map_or(GrantStanding::Renews, |it| it.standing()),
        })
    }

    /// Counts that a server refused the sign-in of `id`, and answers whether the person is to be
    /// asked to sign in again.
    pub(crate) fn note_server_refusal(&self, id: &str) -> bool {
        self.refusals()
            .refused_by_a_server(self.grant_of(id).as_ref())
    }

    /// Has the person asked to sign in to `account` again, whose grant the provider refused once
    /// too often. Only the sign-in the account has is asked about: one being tried is a person's to
    /// hear about now, and what becomes of one it no longer has says nothing about the one it has.
    pub(crate) fn note_sign_in_needed(&self, account: &AccountId, sign_in: SignInNumber) {
        if self.signs_in_with(account, sign_in) {
            self.tell(account, GrantNews::Over);
        }
    }

    /// Has `account` brought back, whose grant was renewed after this core had asked for a token
    /// and there was none, as `had_none` says.
    pub(crate) fn note_grant_renewed(
        &self,
        account: &AccountId,
        sign_in: SignInNumber,
        had_none: bool,
    ) {
        if !(had_none && self.signs_in_with(account, sign_in)) {
            return;
        }
        log::info!(
            "oauth: [{}] the sign-in could not be renewed for a while, and now it is",
            mailcal_account::account_log_handle(account.as_str())
        );
        self.tell(account, GrantNews::Renewed);
    }

    /// Keeps what `account`, a Zoom one, renews its sign-in through, for as long as its meetings
    /// do.
    pub(crate) fn note_zoom_source(&self, account: &str, source: &Arc<GraphTokenSource>) {
        lock(&self.grants.zoom).insert(account.to_owned(), Arc::downgrade(source));
    }

    /// Waits until `until` for the renewals under way in this core and for what they bring to be
    /// handed to the host's store. One cut off is made again at the next launch.
    pub(crate) async fn finish_renewals(&self, until: Instant) {
        let mut sources: Vec<_> = self.live().values().filter_map(Live::source).collect();
        sources.extend(lock(&self.grants.zoom).values().filter_map(Weak::upgrade));
        // Each on a task of its own: a store that does not answer blocks the thread it is asked on,
        // and the wait here could then not end.
        let finished = sources
            .into_iter()
            .map(|source| tokio::spawn(async move { source.finish().await }));
        let finished = futures::future::join_all(finished);
        if tokio::time::timeout_at(until.into(), finished)
            .await
            .is_err()
        {
            log::info!(
                "oauth: a renewal was still under way as the app stopped waiting; it is made again \
                 if its answer is lost"
            );
        }
    }

    /// What `id` renews its sign-in through.
    #[cfg(test)]
    pub(crate) fn tokens(&self, id: &str) -> Arc<GraphTokenSource> {
        let source = self.live().get(id).and_then(Live::source);
        source.expect("an account of this core with a grant")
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

/// Locks a set of accounts, poisoned or not: each is only ever added and taken out.
fn lock<T>(ids: &Mutex<T>) -> MutexGuard<'_, T> {
    ids.lock().unwrap_or_else(PoisonError::into_inner)
}
