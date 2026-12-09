//! How the scheduling assistant is reached: its intents, and the debounce that decides when a
//! change is asked about. What a client draws as running and what the core refuses are one answer
//! (`docs/waiting.md`).

use std::{collections::HashMap, sync::Arc, time::Duration};

use engine_api::{AccountId, CalendarDate, LocalDateTime, Provider, TimeZoneId, is_supported_zone};
use mailcal_viewmodel::scheduling::{Chosen, NotOffered, Offer};

use super::{
    DEBOUNCE, Runner, SHOWN_DAYS_MAX, SchedulingIntent, SchedulingSpan, Session, Timer,
    view::RoomsSlot,
};
use crate::{App, Surface};

impl<P: Provider> App<P> {
    /// Applies `intent`, and signals [`Surface::Scheduling`]. Returns at once: what reaches the
    /// network is asked for off the caller's thread, and `true` says nothing runs it, so the
    /// caller starts [`App::run_scheduling`].
    ///
    /// A change to the time or the people starts the debounce: the core asks once the changes
    /// stop, through the timer the host gave ([`App::set_scheduling_timer`]); without one, at
    /// once.
    pub fn scheduling_intent(&self, intent: SchedulingIntent) -> bool {
        let start = self.apply_scheduling_intent(intent);
        self.observer.surface_changed(Surface::Scheduling);
        start
    }

    fn apply_scheduling_intent(&self, intent: SchedulingIntent) -> bool {
        match intent {
            SchedulingIntent::Open {
                account,
                calendar,
                zone,
                original,
            } => {
                let original = original.as_ref().and_then(|span| match parse_span(span) {
                    Some(Chosen::Timed { start, end }) => Some((start, end)),
                    _ => None,
                });
                self.open_scheduling(&account, &calendar, &zone, original);
                false
            }
            SchedulingIntent::Update { span, people } => {
                let span = parse_span(&span);
                if span.is_none() {
                    log::warn!("scheduling: the time the editor holds was not understood");
                }
                let mut state = self.scheduling_state();
                let Some(session) = state.session.as_mut() else {
                    return false;
                };
                if span.is_some() {
                    session.span = span;
                }
                session.people = people;
                Self::debounced(state)
            }
            SchedulingIntent::ShowDays { first, count } => {
                let Ok(first) = first.parse::<CalendarDate>() else {
                    log::warn!("scheduling: the days shown were not understood");
                    return false;
                };
                let mut state = self.scheduling_state();
                let Some(session) = state.session.as_mut() else {
                    return false;
                };
                session.shown = Some((first, count.clamp(1, SHOWN_DAYS_MAX)));
                Self::debounced(state)
            }
            SchedulingIntent::ListRooms => {
                let mut state = self.scheduling_state();
                let Some(session) = state.session.as_mut() else {
                    return false;
                };
                if matches!(session.offer, Offer::Offered) && session.rooms.wants() {
                    session.rooms = RoomsSlot::Wanted;
                    return state.claim();
                }
                false
            }
            SchedulingIntent::Close => {
                let mut state = self.scheduling_state();
                state.session = None;
                // A timer asked for before now finds nothing to act on.
                state.debounce += 1;
                false
            }
        }
    }

    /// Opens the session for the editor of `calendar` of `account`, in `zone`, replacing any
    /// other. Nothing is opened for a calendar the core does not list or a zone it cannot place.
    fn open_scheduling(
        &self,
        account: &str,
        calendar: &str,
        zone: &str,
        original: Option<(LocalDateTime, LocalDateTime)>,
    ) {
        let zone = TimeZoneId::iana(zone).ok().filter(is_supported_zone);
        let account = AccountId::try_from(account).ok();
        let offer = {
            let cache = self.calendar_cache.lock().expect("calendar cache poisoned");
            cache
                .calendars
                .iter()
                .find(|row| {
                    Some(row.account.as_str()) == account.as_ref().map(AccountId::as_str)
                        && row.id == calendar
                })
                .map(|row| row.can_check_availability)
        };
        let mut state = self.scheduling_state();
        state.debounce += 1;
        state.sessions += 1;
        let (Some(zone), Some(account), Some(offered)) = (zone, account, offer) else {
            log::warn!("scheduling: the editor's calendar or zone is not known");
            state.session = None;
            return;
        };
        state.session = Some(Session {
            id: state.sessions,
            account,
            zone,
            offer: if offered {
                Offer::Offered
            } else {
                Offer::NotOffered(NotOffered::ServerCannot)
            },
            organiser: None,
            organiser_name: None,
            span: None,
            original,
            people: Vec::new(),
            shown: None,
            held: HashMap::new(),
            names: HashMap::new(),
            wanted: false,
            rooms: RoomsSlot::NotAsked,
        });
    }

    /// Starts the debounce for the change just applied: a timer that, once it is the last one
    /// asked for, makes the ask wanted. `true` when there is no timer and nothing runs the ask.
    fn debounced(mut state: std::sync::MutexGuard<'_, super::SchedulingState>) -> bool {
        state.debounce += 1;
        let generation = state.debounce;
        let timer = state.timer.clone();
        let Some(session) = state.session.as_mut() else {
            return false;
        };
        if !matches!(session.offer, Offer::Offered) {
            return false;
        }
        if let Some(Timer(wake)) = timer {
            drop(state);
            wake(DEBOUNCE, generation);
            return false;
        }
        session.wanted = true;
        state.claim()
    }

    /// Gives the core what starts [`App::run_scheduling`] off the caller's thread, for the ask it
    /// starts itself when the debounce ends.
    pub fn set_scheduling_runner(&self, runner: impl Fn() + Send + Sync + 'static) {
        self.scheduling_state().runner = Some(Runner(Arc::new(runner)));
    }

    /// Gives the core what wakes it after a delay: it calls [`App::scheduling_timer_fired`] with
    /// the generation it was given.
    pub fn set_scheduling_timer(&self, timer: impl Fn(Duration, u64) + Send + Sync + 'static) {
        self.scheduling_state().timer = Some(Timer(Arc::new(timer)));
    }

    /// The timer asked for under `generation` ran out. Only the last one asked for acts: the
    /// ask is made wanted and started, so a burst of changes asks once, for where it came to
    /// rest. A late timer, or one for a session since closed, does nothing.
    pub fn scheduling_timer_fired(&self, generation: u64) {
        let runner = {
            let mut state = self.scheduling_state();
            if generation != state.debounce {
                return;
            }
            let Some(session) = state.session.as_mut() else {
                return;
            };
            session.wanted = true;
            if state.claim() {
                let runner = state.runner.clone();
                if runner.is_none() {
                    // Nothing would run it: it waits for the next intent's run.
                    state.started = false;
                }
                runner
            } else {
                None
            }
        };
        self.observer.surface_changed(Surface::Scheduling);
        if let Some(Runner(run)) = runner {
            run();
        }
    }
}

/// The span `span` names, or `None` where it is not a time.
fn parse_span(span: &SchedulingSpan) -> Option<Chosen> {
    if span.all_day {
        let first = span.start.get(..10)?.parse::<CalendarDate>().ok()?;
        let end = span.end.get(..10)?.parse::<CalendarDate>().ok()?;
        (first < end).then_some(Chosen::AllDay { first, end })
    } else {
        let start = span.start.parse::<LocalDateTime>().ok()?;
        let end = span.end.parse::<LocalDateTime>().ok()?;
        (start < end).then_some(Chosen::Timed { start, end })
    }
}
