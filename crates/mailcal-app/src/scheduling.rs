//! The scheduling assistant's session: while an event editor is open, the busy times of the
//! people and rooms on the meeting, kept in memory for that editor alone.
//!
//! The editor's own state stays with the client, which tells the core what it holds
//! ([`SchedulingIntent`]). The core debounces what it is told (one rule for every client), asks
//! the account of the editor's calendar once for everybody and for every day that is wanted, keeps
//! the answers by person and day so that scrolling reuses them, and signals
//! [`Surface::Scheduling`](crate::Surface::Scheduling). A client pulls the projection
//! ([`crate::App::scheduling_grid`]); nothing here reaches a server on the caller's thread.
//!
//! **Privacy.** Busy times are other people's. Nothing is persisted, and nothing logs an
//! address, a name or a server's status text: counts and the account's log handle only
//! (`docs/logging.md`).

use std::{collections::HashMap, sync::Arc, time::Duration};

use engine_api::{AccountId, CalendarAddress, Provider, TimeZoneId};
use mailcal_viewmodel::scheduling::{Chosen, Held, Offer, Person, RowGroup};

mod hooks;
mod intent;
mod plan;
mod run;
mod view;

pub use intent::{
    SchedulingIntent, SchedulingKind, SchedulingPerson, SchedulingRole, SchedulingSpan,
};
pub use view::{RoomEntry, RoomListing, RoomsCoverage, RoomsState};

/// How long after the last change the core waits before it asks, so that typing a name or
/// dragging the time asks once, for where it came to rest.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

/// How long an answer is trusted before it is asked for again.
const STALE_AFTER: Duration = Duration::from_mins(5);

/// How long a failed ask is left before the next change asks again.
const RETRY_AFTER: Duration = Duration::from_secs(15);

/// The most days a client may ask to see at once.
const SHOWN_DAYS_MAX: u32 = 31;

/// How many days the grid shows when the client has not said: the event's day and the next.
const SHOWN_DAYS_DEFAULT: u32 = 2;

/// An answer, and when it arrived.
#[derive(Debug, Clone)]
struct Stamped {
    held: Held,
    at: Duration,
}

/// The editor's session.
#[derive(Debug)]
struct Session {
    /// Which session this is; an answer to an earlier one is dropped.
    id: u64,
    account: AccountId,
    zone: TimeZoneId,
    offer: Offer,
    /// The address the account organises as, read when the first ask is made.
    organiser: Option<String>,
    /// The name the account sends under, the one the event editor shows for the organiser.
    organiser_name: Option<String>,
    span: Option<Chosen>,
    /// The time an existing meeting had when the editor opened.
    original: Option<(engine_api::LocalDateTime, engine_api::LocalDateTime)>,
    people: Vec<SchedulingPerson>,
    /// The days the client's timeline shows, once it has said.
    shown: Option<(engine_api::CalendarDate, u32)>,
    /// What each address was last answered, by canonical address.
    held: HashMap<String, Vec<Stamped>>,
    /// The name the people index gives an address, `None` where it knows none; looked up once.
    names: HashMap<String, Option<String>>,
    /// Whether an ask is wanted: set when the debounce ends, taken when the ask is planned.
    wanted: bool,
    rooms: view::RoomsSlot,
}

/// What starts [`App::run_scheduling`] off the caller's thread, for work the core queues itself.
#[derive(Clone)]
struct Runner(Arc<dyn Fn() + Send + Sync>);

/// What wakes the core after a delay, with the generation it was asked under:
/// [`App::scheduling_timer_fired`] is called with it.
#[derive(Clone)]
struct Timer(Arc<dyn Fn(Duration, u64) + Send + Sync>);

/// The time the core counts answers' age by: a duration from some fixed start.
#[derive(Clone)]
struct Clock(Arc<dyn Fn() -> Duration + Send + Sync>);

impl Default for Clock {
    fn default() -> Self {
        let start = std::time::Instant::now();
        Self(Arc::new(move || start.elapsed()))
    }
}

macro_rules! opaque_debug {
    ($($name:ident),*) => {$(
        impl core::fmt::Debug for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str(stringify!($name))
            }
        }
    )*};
}
opaque_debug!(Runner, Timer, Clock);

/// The scheduling assistant, as the app holds it.
#[derive(Debug, Default)]
pub struct SchedulingState {
    session: Option<Session>,
    /// Grows with every session opened.
    sessions: u64,
    /// Grows with every ask; the higher serial is the newer answer.
    serial: u64,
    runner: Option<Runner>,
    timer: Option<Timer>,
    /// Grows with every timer asked for, so only the last one asked acts.
    debounce: u64,
    /// Whether a run has been started or is running.
    started: bool,
    /// Whether a run is draining the work.
    looping: bool,
    clock: Clock,
}

impl SchedulingState {
    /// Claims the right to start a run: `true` when none is started or running.
    fn claim(&mut self) -> bool {
        !std::mem::replace(&mut self.started, true)
    }

    fn now(&self) -> Duration {
        (self.clock.0)()
    }
}

impl Session {
    /// The canonical key of `address`, or `None` for one that is not an address.
    fn key(address: &str) -> Option<String> {
        CalendarAddress::parse(address)
            .ok()
            .map(|address| address.as_str().to_owned())
    }

    /// The group a roster entry sits in.
    fn group(person: &SchedulingPerson) -> RowGroup {
        match (person.kind, person.role) {
            (SchedulingKind::Room, _) => RowGroup::Rooms,
            (SchedulingKind::Person, SchedulingRole::Required) => RowGroup::Required,
            (SchedulingKind::Person, SchedulingRole::Optional) => RowGroup::Optional,
        }
    }

    /// Everybody on the grid: the organiser, then the roster, each address once.
    fn everybody(&self, image: impl Fn(&str) -> Option<String>) -> Vec<Person> {
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        let organiser = self.organiser.iter().map(|address| {
            (
                address.clone(),
                self.organiser_name.clone(),
                RowGroup::Organiser,
            )
        });
        let roster = self.people.iter().map(|person| {
            (
                person.address.clone(),
                person.name.clone(),
                Self::group(person),
            )
        });
        for (address, name, group) in organiser.chain(roster) {
            let Some(key) = Self::key(&address) else {
                continue;
            };
            if seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            out.push(Person {
                image_path: image(&address),
                held: self.held.get(&key).map_or_else(Vec::new, |answers| {
                    answers.iter().map(|s| s.held.clone()).collect()
                }),
                indexed_name: self.names.get(&key).cloned().flatten(),
                given_name: name,
                address,
                group,
            });
        }
        out
    }
}

impl<P: Provider> crate::App<P> {
    fn scheduling_state(&self) -> std::sync::MutexGuard<'_, SchedulingState> {
        self.scheduling.lock().expect("scheduling mutex poisoned")
    }
}

#[cfg(test)]
mod tests;
