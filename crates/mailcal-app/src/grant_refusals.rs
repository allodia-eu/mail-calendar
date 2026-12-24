//! How often each account's stored grant was refused, or an access token it had just brought, and
//! the one decision taken from both: whether the person is asked to sign in again
//! (`docs/provider-oauth.md` rule 12).
//!
//! A refusal of the grant is counted as the token endpoint answers it, which on a headless launch
//! is before there is an [`App`](crate::App), so this stands on its own until the app takes it over
//! ([`App::count_refusals_in`](crate::App::count_refusals_in)). It is kept in the preferences and
//! read from there each time: another core of the same process, or a background pass in one of its
//! own, may have counted since.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use mailcal_account::{Refusals, RefusedGrant, SignInRefusals, load_preferences};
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
    unwritten: BTreeMap<String, SignInRefusals>,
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
        let refusals = self.change(account, |refusals| refusals.and_the_grant(now));
        RefusedGrant {
            ask: refusals.ask(),
            next_try: refusals.next_try(),
        }
    }

    /// Notes that a server refused a sign-in that its account's token source had something to
    /// present for, and answers whether the person is asked about it. `grant` names the account
    /// whose grant it is: the refusal counts as one of an access token, unless enough was counted
    /// already. `None` is a password or another secret nothing renews, which only the person can
    /// replace.
    pub fn refused_by_a_server(&self, grant: Option<&str>) -> bool {
        let Some(account) = grant else {
            return true;
        };
        let now = (self.clock.0)();
        let counted = self.change(account, |refusals| {
            if refusals.ask() {
                refusals
            } else {
                refusals.and_a_token(now)
            }
        });
        counted.ask()
    }

    /// Notes that the server of an account took an access token of `account`'s grant, which ends
    /// the refusals of those before it.
    pub fn accepted_by_a_server(&self, account: &str) {
        self.change(account, |refusals| SignInRefusals {
            tokens: Refusals::default(),
            ..refusals
        });
    }

    /// Notes that `account`'s grant was renewed, which ends the refusals of the grant and says
    /// nothing about what a server makes of the token it brought. Whether there were any.
    pub fn renewed(&self, account: &str) -> bool {
        let mut any = false;
        self.change(account, |refusals| {
            any = !refusals.grant.is_empty();
            SignInRefusals {
                grant: Refusals::default(),
                ..refusals
            }
        });
        any
    }

    /// Forgets every refusal of `account`'s sign-in: it was replaced or removed.
    pub fn forget(&self, account: &str) {
        self.change(account, |_| SignInRefusals::default());
    }

    /// Whether `account`'s grant, or the last access token it brought, was refused with nothing
    /// accepted since.
    #[must_use]
    pub fn any(&self, account: &str) -> bool {
        !self.read(&self.kept(), account).is_empty()
    }

    /// Whether `account`'s grant itself was refused and not renewed since.
    #[must_use]
    pub fn any_of_the_grant(&self, account: &str) -> bool {
        !self.read(&self.kept(), account).grant.is_empty()
    }

    /// Whether a refused sign-in is one to ask the person about. `grant` is as in
    /// [`Self::refused_by_a_server`], which counts first.
    #[must_use]
    pub fn ask(&self, grant: Option<&str>) -> bool {
        grant.is_none_or(|account| self.read(&self.kept(), account).ask())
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

    /// Replaces what is counted for `account` by what `change` makes of it, and answers that.
    fn change(
        &self,
        account: &str,
        change: impl FnOnce(SignInRefusals) -> SignInRefusals,
    ) -> SignInRefusals {
        let mut kept = self.kept();
        let before = self.read(&kept, account);
        let after = change(before);
        if after != before {
            kept.write(account, after);
        }
        after
    }

    fn read(&self, kept: &Kept, account: &str) -> SignInRefusals {
        if let Some(unwritten) = kept.unwritten.get(account) {
            return *unwritten;
        }
        let prefs = match (&kept.file, &self.path) {
            (Some(file), _) => file.load(),
            (None, Some(path)) => load_preferences(path),
            (None, None) => return SignInRefusals::default(),
        };
        prefs
            .sign_in_refusals
            .get(account)
            .copied()
            .unwrap_or_default()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().expect("grant refusals mutex poisoned")
    }
}

impl Kept {
    fn write(&mut self, account: &str, refusals: SignInRefusals) {
        let account = account.to_owned();
        let Some(file) = &self.file else {
            self.unwritten.insert(account, refusals);
            return;
        };
        file.edit(move |prefs| {
            if refusals.is_empty() {
                prefs.sign_in_refusals.remove(&account);
            } else {
                prefs.sign_in_refusals.insert(account.clone(), refusals);
            }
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
