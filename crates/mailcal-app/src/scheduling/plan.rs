//! What to ask: the days wanted, less the days an answer still holds.
//!
//! Answers are kept by person and day: a person's day is held while an answer covering it is
//! younger than [`STALE_AFTER`], or, for an ask that failed, [`RETRY_AFTER`]. Scrolling to a day
//! already held asks nothing; scrolling to one that is not asks for it, and for everyone else's
//! day beside it, in as few requests as there are stretches of days missing.

use std::{collections::BTreeSet, time::Duration};

use engine_api::{CalendarAddress, PersonBusy, UtcRange, day_bounds_utc};
use mailcal_viewmodel::{
    calendar::days::{date_at, day_number},
    scheduling::{Chosen, SUGGESTION_DAYS_AHEAD},
};

use super::{RETRY_AFTER, SHOWN_DAYS_DEFAULT, STALE_AFTER, Session, Stamped};

/// One request: everyone who lacks something in `range`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Query {
    pub(super) range: UtcRange,
    pub(super) addresses: Vec<CalendarAddress>,
}

/// The civil day numbers the session wants answered: the event's days through
/// [`SUGGESTION_DAYS_AHEAD`] after, and the days the client shows.
pub(super) fn wanted_days(session: &Session) -> BTreeSet<i64> {
    let mut days = BTreeSet::new();
    let Some(span) = session.span else {
        return days;
    };
    let (first, last) = match span {
        Chosen::Timed { start, end } => (
            day_number(date_of(start.year(), start.month(), start.day())),
            day_number(date_of(end.year(), end.month(), end.day())),
        ),
        Chosen::AllDay { first, end } => (
            day_number(first),
            (day_number(end) - 1).max(day_number(first)),
        ),
    };
    days.extend(first..=last + i64::from(SUGGESTION_DAYS_AHEAD));
    let (shown_first, count) = session.shown.map_or_else(
        || (date_at(first), SHOWN_DAYS_DEFAULT),
        |(date, count)| (date, count),
    );
    let shown_first = day_number(shown_first);
    days.extend(shown_first..shown_first + i64::from(count));
    days
}

fn date_of(year: i32, month: u8, day: u8) -> engine_api::CalendarDate {
    engine_api::CalendarDate::new(year, month, day).expect("a date taken from a wall clock")
}

/// Whether `stamped` still holds the day `[start, end)`.
fn holds(
    stamped: &Stamped,
    start: engine_api::UtcDateTime,
    end: engine_api::UtcDateTime,
    now: Duration,
) -> bool {
    let age = now.saturating_sub(stamped.at);
    let limit = match &stamped.held.busy {
        PersonBusy::Unknown {
            reason: engine_api::BusyUnknown::NotAnswered,
            ..
        } => RETRY_AFTER,
        _ => STALE_AFTER,
    };
    age < limit && stamped.held.range.start() <= start && end <= stamped.held.range.end()
}

/// The requests that make the session whole at `now`: none while every wanted day is held for
/// everybody.
pub(super) fn plan(session: &Session, addresses: &[CalendarAddress], now: Duration) -> Vec<Query> {
    let days = wanted_days(session);
    // For each address, the wanted days it lacks.
    let mut lacking: Vec<(&CalendarAddress, BTreeSet<i64>)> = Vec::new();
    for address in addresses {
        let held = session.held.get(address.as_str());
        let missing: BTreeSet<i64> = days
            .iter()
            .copied()
            .filter(|&day| {
                let Ok(bounds) = day_bounds_utc(date_at(day), &session.zone) else {
                    return false;
                };
                !held.is_some_and(|all| {
                    all.iter()
                        .any(|stamped| holds(stamped, bounds.start(), bounds.end(), now))
                })
            })
            .collect();
        if !missing.is_empty() {
            lacking.push((address, missing));
        }
    }
    let wanted: BTreeSet<i64> = lacking
        .iter()
        .flat_map(|(_, days)| days.iter().copied())
        .collect();
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for day in wanted {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == day => *last = day,
            _ => runs.push((day, day)),
        }
    }
    runs.into_iter()
        .filter_map(|(first, last)| {
            let start = day_bounds_utc(date_at(first), &session.zone).ok()?.start();
            let end = day_bounds_utc(date_at(last), &session.zone).ok()?.end();
            let range = UtcRange::new(start, end).ok()?;
            let addresses = lacking
                .iter()
                .filter(|(_, days)| days.range(first..=last).next().is_some())
                .map(|(address, _)| (*address).clone())
                .collect();
            Some(Query { range, addresses })
        })
        .collect()
}
