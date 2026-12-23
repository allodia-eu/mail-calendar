//! How often each account's stored grant was refused, and the one decision taken from it: whether
//! the person is asked to sign in again (`docs/provider-oauth.md` rule 12).
//!
//! A refusal is counted as the token endpoint answers it, which on a headless launch is before
//! there is an [`App`](crate::App), so this stands on its own until the app takes it over
//! ([`App::count_refusals_in`](crate::App::count_refusals_in)). It is kept in the preferences and
//! read from there each time: another core of the same process, or a background pass in one of its
//! own, may have counted since.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use mailcal_account::{RefusedGrant, SignInRefusals, load_preferences};
use time::OffsetDateTime;

use crate::preferences_file::PreferencesFile;

/// The wall clock.
struct Clock(Arc<dyn Fn() -> OffsetDateTime + Send + Sync>);

impl Default for Clock {
    fn default() -> Self {
        Self(Arc::new(OffsetDateTime::now_utc))
    }
}

/// Every account's refusals, by the id of the account that holds the grant.
#[derive(Default)]
pub struct GrantRefusals {
    /// Where they are read until the app's own handle on the file is here; `None` keeps them in
    /// memory.
    path: Option<PathBuf>,
    kept: Mutex<Kept>,
    clock: Clock,
}

#[derive(Default)]
struct Kept {
    file: Option<PreferencesFile>,
    /// What changed since the file was last read, while nothing can write it.
    unwritten: BTreeMap<String, Option<SignInRefusals>>,
}

impl core::fmt::Debug for GrantRefusals {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // The ids are addresses.
        f.debug_struct("GrantRefusals").finish_non_exhaustive()
    }
}

impl GrantRefusals {
    /// The refusals the preferences at `path` hold.
    #[must_use]
    pub fn stored_in(path: PathBuf) -> Self {
        Self {
            path: Some(path),
            ..Self::default()
        }
    }

    /// Counts one refusal of `account`'s grant, and decides what comes of it.
    pub fn refused(&self, account: &str) -> RefusedGrant {
        let now = (self.clock.0)();
        let mut kept = self.kept();
        let refusals = self
            .read(&kept, account)
            .unwrap_or_default()
            .and_another(now);
        kept.write(account, Some(refusals));
        RefusedGrant {
            ask: refusals.ask(now),
            next_try: refusals.next_try(),
        }
    }

    /// Forgets the refusals of `account`'s grant: it was renewed, replaced or removed. Whether
    /// there were any.
    pub fn forget(&self, account: &str) -> bool {
        let mut kept = self.kept();
        let any = self.read(&kept, account).is_some();
        if any {
            kept.write(account, None);
        }
        any
    }

    /// Whether `account`'s grant was refused and not renewed since.
    #[must_use]
    pub fn any(&self, account: &str) -> bool {
        self.read(&self.kept(), account).is_some()
    }

    /// Whether a refused sign-in is one to ask the person about. `grant` names the account whose
    /// grant it is: that is asked about once the grant itself was refused often enough, whichever
    /// server did the refusing, because a new sign-in brings nothing a renewal does not. `None` is
    /// a password or another secret nothing renews, which only the person can replace.
    #[must_use]
    pub fn ask(&self, grant: Option<&str>) -> bool {
        let Some(account) = grant else {
            return true;
        };
        let now = (self.clock.0)();
        self.read(&self.kept(), account)
            .is_some_and(|refusals| refusals.ask(now))
    }

    /// Writes to `file` from now on, with what was counted before.
    pub(crate) fn keep_in(&self, file: PreferencesFile) {
        if !file.is_stored() {
            return;
        }
        let mut kept = self.kept();
        kept.file = Some(file);
        for (account, refusals) in std::mem::take(&mut kept.unwritten) {
            kept.write(&account, refusals);
        }
    }

    fn read(&self, kept: &Kept, account: &str) -> Option<SignInRefusals> {
        if let Some(unwritten) = kept.unwritten.get(account) {
            return *unwritten;
        }
        let prefs = match (&kept.file, &self.path) {
            (Some(file), _) => file.load(),
            (None, Some(path)) => load_preferences(path),
            (None, None) => return None,
        };
        prefs.sign_in_refusals.get(account).copied()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().expect("grant refusals mutex poisoned")
    }
}

impl Kept {
    fn write(&mut self, account: &str, refusals: Option<SignInRefusals>) {
        let account = account.to_owned();
        let Some(file) = &self.file else {
            self.unwritten.insert(account, refusals);
            return;
        };
        file.edit(move |prefs| {
            match refusals {
                Some(refusals) => prefs.sign_in_refusals.insert(account.clone(), refusals),
                None => prefs.sign_in_refusals.remove(&account),
            };
        });
    }
}

#[cfg(test)]
impl GrantRefusals {
    /// The same, on a clock the test sets.
    pub(crate) fn on_clock(
        mut self,
        now: impl Fn() -> OffsetDateTime + Send + Sync + 'static,
    ) -> Self {
        self.clock = Clock(Arc::new(now));
        self
    }
}

#[cfg(test)]
#[path = "grant_refusals_tests.rs"]
mod tests;
