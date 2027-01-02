//! The stored part of every account, once per data directory of the process.
//!
//! A host can have two cores over one data directory: a background pass still under way when the
//! app opens. Each has token sources, connections and a runtime of its own, but what is stored of
//! an account is one thing, so both change and serialise the same entry here. An entry of a
//! core's own would hold the tokens and settings of when that core was opened, and storing it
//! would undo what the other has stored since.
//!
//! It lives as long as a core uses it. Two data directories share nothing.
//!
//! **Lock order**: an account's write lock ([`StoredAccounts::writing`]), then a memory lock
//! ([`StoredAccounts::entries`], a Zoom grant's), then a core's own. Never two accounts' write
//! locks at once, never a write lock while a memory lock is held; a debug build asserts both.

use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet, HashMap},
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
};

use engine_api::AccountId;
use mailcal_account::{AccountShape, RefreshStates, Secret, SignInCredential, ZoomConfig};

use super::{documents::Documents, opened::SignIn};
use crate::ConnectedAccount;

/// See the module's own words.
#[derive(Default)]
pub(crate) struct StoredAccounts {
    entries: Mutex<Entries>,
    write_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    #[cfg(test)]
    waited: Mutex<BTreeMap<String, usize>>,
    documents: Arc<Documents>,
    zoom: Mutex<HashMap<String, ZoomGrant>>,
    /// What is known about renewing each sign-in; `None` where there is no directory to keep it
    /// in.
    renewals: Option<Arc<RefreshStates>>,
}

impl std::fmt::Debug for StoredAccounts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredAccounts").finish_non_exhaustive()
    }
}

/// Every account that has connected or was read from the host's store, and beside them those
/// being tried.
#[derive(Default)]
pub(crate) struct Entries {
    accounts: HashMap<String, ConnectedAccount>,
    /// The sign-in of each of `accounts`.
    pub(super) sign_ins: HashMap<String, SignIn>,
    /// The earliest first.
    pub(super) trials: Vec<Trial>,
    pub(super) last_trial: u64,
    /// By account, the token of the sign-in last tried and not kept, when its server renewed it.
    pub(crate) given_up: HashMap<String, GivenUp>,
}

/// A token somebody may still hand in, and the one its server takes instead by now.
pub(crate) struct GivenUp {
    pub(super) given: Secret,
    pub(super) now: Secret,
}

/// An account being tried: new, or to replace the one of its id.
pub(super) struct Trial {
    pub(super) number: u64,
    pub(super) id: String,
    pub(super) stored: ConnectedAccount,
    pub(super) sign_in: SignIn,
    /// The refresh token in the config it was handed in with.
    pub(super) given: Option<Secret>,
    /// The settings it was given at the start, before the changes it makes on purpose.
    pub(super) since: AccountShape,
}

impl Entries {
    /// Takes `stored` and its sign-in in, in place of what `id` had.
    pub(super) fn install(&mut self, id: &str, stored: ConnectedAccount, sign_in: SignIn) {
        self.accounts.insert(id.to_owned(), stored);
        self.sign_ins.insert(id.to_owned(), sign_in);
    }

    /// What is stored of `id`, and each account being tried as it.
    pub(super) fn every_one_of(&mut self, id: &str) -> impl Iterator<Item = &mut ConnectedAccount> {
        let trying = self.trials.iter_mut().filter(move |trial| trial.id == id);
        self.accounts
            .get_mut(id)
            .into_iter()
            .chain(trying.map(|trial| &mut trial.stored))
    }

    /// Every account, and each being tried, with its id.
    pub(super) fn every_one(&self) -> impl Iterator<Item = (&String, &ConnectedAccount)> {
        let trying = self.trials.iter().map(|trial| (&trial.id, &trial.stored));
        self.accounts.iter().chain(trying)
    }

    /// Forgets `id`, and whatever was being tried in its place.
    pub(super) fn forget(&mut self, id: &str) {
        self.accounts.remove(id);
        self.sign_ins.remove(id);
        self.trials.retain(|trial| trial.id != id);
        self.given_up.remove(id);
    }

    /// Lets go of the trial `number`. When its server renewed the token it was handed in with,
    /// the newer one is kept for whoever hands in that config again.
    pub(super) fn give_up(&mut self, number: u64) {
        let Some(at) = self.trials.iter().position(|one| one.number == number) else {
            return;
        };
        let trial = self.trials.remove(at);
        // A trial that keeps the account's own sign-in gives up no token: the account has it.
        let current = self.sign_ins.get(&trial.id).map(SignIn::number);
        if current == Some(trial.sign_in.number()) {
            return;
        }
        if let (Some(given), Some(now)) = (trial.given, trial.stored.refresh_token())
            && given.expose() != now.expose()
        {
            let now = now.clone();
            self.given_up.insert(trial.id, GivenUp { given, now });
        }
    }

    /// Has `stored` and `sign_in` go on with the token their server gave when this config was
    /// tried before, and returns the one it was handed in with.
    pub(super) fn take_up(
        &self,
        id: &str,
        stored: &mut ConnectedAccount,
        sign_in: &SignIn,
    ) -> Option<Secret> {
        let token = stored.refresh_token_mut()?;
        let given = token.clone();
        if let Some(before) = self.given_up.get(id)
            && before.given.expose() == given.expose()
            && let SignIn::Grant(credential) = sign_in
        {
            *token = before.now.clone();
            credential.present(before.now.expose().to_owned());
        }
        Some(given)
    }
}

impl Deref for Entries {
    type Target = HashMap<String, ConnectedAccount>;

    fn deref(&self) -> &Self::Target {
        &self.accounts
    }
}

impl DerefMut for Entries {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.accounts
    }
}

/// A Zoom account's grant as it is stored, and the tokens it was last given.
pub(crate) struct ZoomGrant {
    pub(crate) config: ZoomConfig,
    pub(crate) credential: SignInCredential,
}

/// What a data directory keeps for the life of the process.
#[derive(Default)]
struct Directory {
    /// Weak, so an account's secrets leave memory with the last core that uses them.
    accounts: Weak<StoredAccounts>,
    documents: Arc<Documents>,
}

static DIRECTORIES: Mutex<BTreeMap<PathBuf, Directory>> = Mutex::new(BTreeMap::new());

thread_local! {
    /// The memory locks and the write locks this thread holds.
    static HELD: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

/// Whether this thread holds a memory lock or a write lock.
#[cfg(test)]
pub(crate) fn holds_an_account_lock() -> bool {
    HELD.get() != (0, 0)
}

impl StoredAccounts {
    /// Those of `data_dir`, which every core opened over it uses.
    pub(crate) fn of(data_dir: &Path) -> Arc<Self> {
        let dir = data_dir
            .canonicalize()
            .unwrap_or_else(|_| data_dir.to_path_buf());
        let mut directories = DIRECTORIES.lock().unwrap_or_else(PoisonError::into_inner);
        let directory = directories.entry(dir).or_default();
        directory.accounts.upgrade().unwrap_or_else(|| {
            let accounts = Arc::new(Self {
                documents: Arc::clone(&directory.documents),
                renewals: Some(RefreshStates::of(data_dir)),
                ..Self::default()
            });
            directory.accounts = Arc::downgrade(&accounts);
            accounts
        })
    }

    pub(crate) fn entries(&self) -> MemoryGuard<'_, Entries> {
        MemoryGuard::new(&self.entries)
    }

    /// Each Zoom account's grant, by account.
    pub(crate) fn zoom(&self) -> MemoryGuard<'_, HashMap<String, ZoomGrant>> {
        MemoryGuard::new(&self.zoom)
    }

    /// How many writes of `id` found another under way and waited for it.
    #[cfg(test)]
    pub(crate) fn waited(&self, id: &str) -> usize {
        self.waited.lock().unwrap().get(id).copied().unwrap_or(0)
    }

    pub(crate) const fn documents(&self) -> &Arc<Documents> {
        &self.documents
    }

    /// Has `sign_in` go on, as the one stored for `id`, from what is known about renewing it.
    /// Before anything asks it for a token.
    pub(crate) fn restored(&self, id: &str, sign_in: &SignInCredential) {
        if let Ok(id) = AccountId::try_from(id) {
            sign_in.restored(self.renewals.as_ref(), &id);
        }
    }

    /// Has `sign_in` be the one a person gave `id` just now: nothing known before is about it.
    pub(crate) fn signed_in(&self, id: &str, sign_in: &SignInCredential) {
        if let Ok(id) = AccountId::try_from(id) {
            sign_in.signed_in(self.renewals.as_ref(), &id);
        }
    }

    /// Forgets what is known about renewing the sign-in of `id`, which was removed.
    pub(crate) fn forget_renewals(&self, id: &str) {
        if let (Some(renewals), Ok(account)) = (&self.renewals, AccountId::try_from(id))
            && let Err(err) = renewals.forget(&account)
        {
            log::warn!(
                "oauth: [{}] what was noted about renewing a removed account's sign-in could not \
                 be removed ({err})",
                mailcal_account::account_log_handle(id),
            );
        }
    }

    /// Lets go of every account, each under its write lock, as one that was erased.
    pub(crate) fn forget_every_one(&self) {
        let mut ids: BTreeSet<String> = self.documents.every_account();
        ids.extend(self.entries().every_one().map(|(id, _)| id.clone()));
        ids.extend(self.entries().given_up.keys().cloned());
        ids.extend(self.zoom().keys().cloned());
        for id in ids {
            self.writing(&id, || {
                self.entries().forget(&id);
                self.zoom().remove(&id);
                self.forget_renewals(&id);
                self.documents.erased(&id);
            });
        }
    }

    /// Runs `write` under `id`'s write lock, which every core of the process takes. A write that
    /// panicked left nothing half done in here, so the next one goes ahead.
    pub(crate) fn writing<T>(&self, id: &str, write: impl FnOnce() -> T) -> T {
        let (memory, writes) = HELD.get();
        debug_assert_eq!(memory, 0, "a write lock taken under a memory lock");
        debug_assert_eq!(writes, 0, "two accounts' write locks at once");
        let account = Arc::clone(
            self.write_locks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(id.to_owned())
                .or_default(),
        );
        #[cfg(test)]
        if matches!(account.try_lock(), Err(std::sync::TryLockError::WouldBlock)) {
            *self
                .waited
                .lock()
                .unwrap()
                .entry(id.to_owned())
                .or_default() += 1;
        }
        let _writing = account.lock().unwrap_or_else(PoisonError::into_inner);
        let _noted = Noted::new((0, 1));
        write()
    }
}

/// A memory lock, noted for as long as it is held.
pub(crate) struct MemoryGuard<'a, T> {
    guard: MutexGuard<'a, T>,
    _noted: Noted,
}

impl<'a, T> MemoryGuard<'a, T> {
    fn new(lock: &'a Mutex<T>) -> Self {
        Self {
            guard: lock.lock().unwrap_or_else(PoisonError::into_inner),
            _noted: Noted::new((1, 0)),
        }
    }
}

impl<T> Deref for MemoryGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T> DerefMut for MemoryGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

/// Counts a lock in [`HELD`] until it is dropped.
struct Noted((u32, u32));

impl Noted {
    fn new(taken: (u32, u32)) -> Self {
        let (memory, writes) = HELD.get();
        HELD.set((memory + taken.0, writes + taken.1));
        Self(taken)
    }
}

impl Drop for Noted {
    fn drop(&mut self) {
        let (memory, writes) = HELD.get();
        HELD.set((memory - self.0.0, writes - self.0.1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Also an account of which nothing else is known: its sign-in was tried and never stored.
    #[test]
    fn letting_go_of_every_account_lets_go_of_the_sign_ins_given_up_on() {
        let accounts = StoredAccounts::default();
        let token = |text: &str| Secret::new(text.to_owned());
        let (given, now) = (token("t0"), token("t1"));
        let given_up = GivenUp { given, now };
        accounts.entries().given_up.insert("a".to_owned(), given_up);

        accounts.forget_every_one();

        assert!(accounts.entries().given_up.is_empty());
    }

    #[test]
    fn a_data_directory_has_one_set_of_accounts_for_as_long_as_a_core_uses_it() {
        let dir = crate::tests::temp_data_dir("stored-accounts-dir");
        std::fs::create_dir_all(&dir).unwrap();
        let first = StoredAccounts::of(&dir);
        let second = StoredAccounts::of(&dir.join("."));
        assert!(Arc::ptr_eq(&first, &second));

        first.writing("a", || ());
        drop(first);
        assert!(second.write_locks.lock().unwrap().contains_key("a"));
        drop(second);
        let after = StoredAccounts::of(&dir);
        assert!(after.write_locks.lock().unwrap().is_empty());
    }

    #[test]
    #[should_panic(expected = "a write lock taken under a memory lock")]
    fn a_write_lock_is_not_taken_under_a_memory_lock() {
        let accounts = StoredAccounts::default();
        let _entries = accounts.entries();
        accounts.writing("a", || ());
    }

    #[test]
    #[should_panic(expected = "two accounts' write locks at once")]
    fn two_write_locks_are_not_taken_at_once() {
        let accounts = StoredAccounts::default();
        accounts.writing("a", || accounts.writing("b", || ()));
    }
}
