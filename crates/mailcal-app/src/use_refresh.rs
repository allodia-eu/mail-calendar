//! What a refresh says about a calendar or address book that connected beside a working account,
//! and what a pass says about the account's own server.
//!
//! A dial records why a use did not connect. A use that connected and then stops answering is
//! dialled by nobody, so its refreshes say it instead (`docs/accounts.md` rule 16): two refreshes
//! in a row that reached nothing record it [`UseProblem::Unreachable`], as a dial that could not
//! reach it does, so one lost request is not an outage; a refresh that reaches the server takes
//! it away. Unreachable is the only problem a refresh raises or clears, since every other one is
//! an answer only a dial gets. A refresh while the device is offline says nothing about the
//! server, and counts for nothing.
//!
//! The account's own passes (its mail, or the use it learns its connectivity from) take the same
//! rule ([`App::note_account_pass`]), and a pass the device slept through counts for nothing too.

use std::time::{Duration, Instant, SystemTime};

use engine_api::{AccountId, Provider};

use super::{UseProblem, UseProblems, UseState};
use crate::{App, protocol::Surface};

/// How many refreshes in a row must reach nothing before the use is recorded unreachable.
pub(crate) const MISSES_BEFORE_UNREACHABLE: u8 = 2;

/// Which use a refresh synced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefreshedUse {
    /// The account's calendar.
    Calendar,
    /// The account's address books.
    Contacts,
}

/// Refreshes in a row that reached nothing, per use, and the account's own passes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Misses {
    calendar: u8,
    contacts: u8,
    account: u8,
}

/// How much longer a pass may have taken on the wall clock than awake before the device is taken
/// to have slept through it. Far above a clock's drift over a pass, far below a nap.
const SLEPT_AFTER: Duration = Duration::from_secs(30);

/// When a pass started, on two clocks and the host's count of wakes. The wall clock runs on while
/// the device sleeps, and the monotonic one stops on macOS, iOS, Linux and Android, so a pass whose
/// wall time is well past its awake time was frozen by a sleep. Windows' monotonic clock runs on
/// through sleep, so its host reports each wake instead (`Intent::ReportDeviceWoke`). Either way
/// the pass's failures are the network the device woke without.
pub(crate) struct PassClock {
    wall: SystemTime,
    awake: Instant,
    wakes: u64,
}

impl PassClock {
    /// When the pass started, on the monotonic clock.
    pub(crate) fn began(&self) -> Instant {
        self.awake
    }

    /// Whether the device slept during the pass, judged against `wakes` now.
    fn slept(&self, wakes: u64) -> bool {
        wakes != self.wakes
            || SystemTime::now()
                .duration_since(self.wall)
                .is_ok_and(|wall| slept(wall, self.awake.elapsed()).is_some())
    }
}

fn slept(wall: Duration, awake: Duration) -> Option<Duration> {
    wall.checked_sub(awake).filter(|gap| *gap > SLEPT_AFTER)
}

impl UseState {
    /// Folds one refresh of `account`'s `refreshed` use, which `reached` its server or did not,
    /// into what is recorded. Reports whether the problems changed.
    fn refreshed(&mut self, account: &str, refreshed: RefreshedUse, reached: bool) -> bool {
        let before = self.problems.get(account).copied().unwrap_or_default();
        let mut misses = self.misses.get(account).copied().unwrap_or_default();
        let (problem, count) = match refreshed {
            RefreshedUse::Calendar => (before.calendar, &mut misses.calendar),
            RefreshedUse::Contacts => (before.contacts, &mut misses.contacts),
        };
        let now = if reached {
            *count = 0;
            problem.filter(|problem| *problem != UseProblem::Unreachable)
        } else if problem.is_some() {
            *count = 0;
            problem
        } else {
            *count = count.saturating_add(1);
            (*count >= MISSES_BEFORE_UNREACHABLE).then(|| {
                *count = 0;
                UseProblem::Unreachable
            })
        };
        if misses == Misses::default() {
            self.misses.remove(account);
        } else {
            self.misses.insert(account.to_owned(), misses);
        }
        let after = match refreshed {
            RefreshedUse::Calendar => UseProblems {
                calendar: now,
                ..before
            },
            RefreshedUse::Contacts => UseProblems {
                contacts: now,
                ..before
            },
        };
        if after == before {
            return false;
        }
        if after == UseProblems::default() {
            self.problems.remove(account);
        } else {
            self.problems.insert(account.to_owned(), after);
        }
        true
    }
}

impl UseState {
    /// Folds one counted pass of the account's own server: `Some(true)` when it was reached,
    /// `Some(false)` at the second miss in a row, `None` at a first miss, which changes nothing.
    fn account_pass(&mut self, account: &str, reached: bool) -> Option<bool> {
        let mut misses = self.misses.get(account).copied().unwrap_or_default();
        let verdict = if reached {
            misses.account = 0;
            Some(true)
        } else {
            misses.account = misses.account.saturating_add(1);
            (misses.account >= MISSES_BEFORE_UNREACHABLE).then_some(false)
        };
        if misses == Misses::default() {
            self.misses.remove(account);
        } else {
            self.misses.insert(account.to_owned(), misses);
        }
        verdict
    }
}

impl<P: Provider> App<P> {
    /// The clock a pass starts on.
    pub(crate) fn pass_clock(&self) -> PassClock {
        PassClock {
            wall: SystemTime::now(),
            awake: Instant::now(),
            wakes: self
                .use_problems
                .lock()
                .expect("use-problems mutex poisoned")
                .wakes,
        }
    }

    /// Counts a wake the host reported, so a pass running across it counts for nothing.
    pub(crate) fn note_device_woke(&self) {
        log::info!("device: woke from sleep");
        let mut state = self
            .use_problems
            .lock()
            .expect("use-problems mutex poisoned");
        state.wakes = state.wakes.wrapping_add(1);
    }

    /// Records whether a pass of `account` (`a{acct}` in the log) `reached` its server: reached
    /// clears the outage at once, and two counted misses in a row raise it, so one lost pass is
    /// not an outage. A miss counts for nothing while the device is offline or when the device
    /// slept through the pass (`clock`). Returns whether the pass counted.
    pub(crate) fn note_account_pass(
        &self,
        account: &AccountId,
        acct: usize,
        reached: bool,
        clock: &PassClock,
    ) -> bool {
        if !reached {
            if !self.is_online() {
                log::info!("a{acct}: reached nothing while offline; counts for nothing");
                return false;
            }
            let wakes = self
                .use_problems
                .lock()
                .expect("use-problems mutex poisoned")
                .wakes;
            if clock.slept(wakes) {
                log::info!("a{acct}: reached nothing across a sleep; counts for nothing");
                return false;
            }
        }
        let verdict = self
            .use_problems
            .lock()
            .expect("use-problems mutex poisoned")
            .account_pass(account.as_str(), reached);
        match verdict {
            Some(reachable) => self.set_account_reachable(account, reachable),
            None => log::info!("a{acct}: reached nothing once; said if the next pass does too"),
        }
        true
    }

    /// Records what a refresh of `account`'s `refreshed` use learned: `reached` is the pass's
    /// verdict (`sync_account::reachability`), `None` when it says nothing. Signals
    /// [`Surface::Connectivity`] and returns `true` only when the use's problem changed.
    pub(crate) fn note_use_refreshed(
        &self,
        account: &AccountId,
        refreshed: RefreshedUse,
        reached: Option<bool>,
    ) -> bool {
        let Some(reached) = reached else {
            return false;
        };
        if !reached && !self.is_online() {
            return false;
        }
        let changed = self
            .use_problems
            .lock()
            .expect("use-problems mutex poisoned")
            .refreshed(account.as_str(), refreshed, reached);
        if changed {
            self.observer.surface_changed(Surface::Connectivity);
        }
        changed
    }
}

#[cfg(test)]
#[path = "use_refresh_tests.rs"]
mod tests;

#[cfg(test)]
mod clock_tests {
    use std::time::{Duration, Instant, SystemTime};

    use super::{PassClock, slept};

    #[test]
    fn a_wake_the_host_reported_is_a_sleep() {
        let clock = PassClock {
            wall: SystemTime::now(),
            awake: Instant::now(),
            wakes: 3,
        };
        assert!(!clock.slept(3));
        assert!(clock.slept(4));
    }

    #[test]
    fn a_pass_frozen_by_a_sleep_is_told_from_a_slow_one() {
        let secs = Duration::from_secs;
        assert_eq!(slept(secs(1290), secs(76)), Some(secs(1214)));
        assert_eq!(slept(secs(80), secs(76)), None, "a slow pass did not sleep");
        assert_eq!(
            slept(secs(70), secs(76)),
            None,
            "a clock set back is no sleep"
        );
    }
}
