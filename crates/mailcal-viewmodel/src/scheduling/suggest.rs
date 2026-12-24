//! Whether somebody is free over a stretch of time, whether everyone is, and the times worth
//! suggesting.
//!
//! One rule decides all three: somebody is free over a stretch only when an answer covers the
//! whole stretch and no period that stops a meeting lies inside it. Anything else is unchecked,
//! which is not free.

use engine_api::TimeZoneId;

use super::{
    RowGroup,
    instants::{DAY_MINUTES, date_of, day_span, from_wall, wall_at, wall_day, wall_string},
    knowledge::{Held, Knowledge, knowledge},
};

/// The first minute of the day a suggested time may start at: 08:00, in the editor's zone.
pub const SUGGESTION_DAY_START_MINUTE: u32 = 8 * 60;
/// The minute of the day a suggested time must end by: 18:00, in the editor's zone.
pub const SUGGESTION_DAY_END_MINUTE: u32 = 18 * 60;
/// How far apart suggested times may start, in minutes.
pub const SUGGESTION_STEP_MINUTES: u32 = 15;
/// How many times are suggested at most.
pub const SUGGESTION_LIMIT: usize = 5;
/// How many days after the event's own day are searched; the answer is asked for as far.
pub const SUGGESTION_DAYS_AHEAD: u32 = 7;

/// What is known about one person over one stretch of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Span {
    /// Answered, and nothing that stops a meeting lies inside it.
    Free,
    /// Answered, and something that stops a meeting lies inside it.
    Busy,
    /// Answered, but not over all of it: the rest is outside the window answered for. It blocks
    /// a meeting that needs the person, since it cannot be called free.
    Partial,
    /// Not answered at all: loading, or the server gave no busy times.
    Unchecked,
}

/// Whether the answer `knowledge` leaves `span` (epoch minutes) free, within one local day.
pub(super) fn within_day(knowledge: &Knowledge, span: (i64, i64)) -> Span {
    let Knowledge::Answered { window, periods } = knowledge else {
        return Span::Unchecked;
    };
    let stops = periods
        .iter()
        .any(|&(from, to, kind)| kind.blocks() && from < span.1 && span.0 < to);
    if stops {
        Span::Busy
    } else if span.0 < window.0 || window.1 < span.1 {
        Span::Partial
    } else {
        Span::Free
    }
}

/// Whether `held` leaves `span` free, over every local day it touches.
pub(super) fn over(
    held: &[Held],
    span: (i64, i64),
    zone: &TimeZoneId,
    days: (i64, i64),
    original: Option<(i64, i64)>,
) -> Span {
    let mut result = Span::Free;
    for day in days.0..=days.1 {
        let Some(bounds) = day_span(date_of(day), zone) else {
            return Span::Unchecked;
        };
        let part = (span.0.max(bounds.0), span.1.min(bounds.1));
        if part.0 >= part.1 {
            continue;
        }
        match within_day(&knowledge(held, bounds, original), part) {
            Span::Busy => return Span::Busy,
            Span::Unchecked | Span::Partial => result = Span::Unchecked,
            Span::Free => {}
        }
    }
    result
}

/// One person as the suggestions see them.
pub(super) struct Candidate<'a> {
    pub(super) group: RowGroup,
    pub(super) held: &'a [Held],
}

/// A time worth proposing for the meeting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The start as the editor's wall clock, `YYYY-MM-DDTHH:MM:SS`.
    pub start: String,
    /// The end, same terms.
    pub end: String,
    /// The start's day column, an index into the grid's days; negative or past the last day
    /// where the day is not shown.
    pub day: i32,
    /// Wall-clock minutes from midnight where it starts.
    pub start_minutes: u32,
    /// Wall-clock minutes where it ends.
    pub end_minutes: u32,
    /// How many optional people are busy then.
    pub optional_busy: u32,
    /// How many people and rooms could not be checked then.
    pub not_checked: u32,
}

/// What the suggestions are drawn for.
pub(super) struct Ask<'a> {
    pub(super) zone: &'a TimeZoneId,
    /// The chosen start's civil day number, which the search starts on.
    pub(super) first_day: i64,
    /// The first shown day's civil day number, for the column of a suggestion.
    pub(super) shown_from: i64,
    /// The chosen duration, in wall-clock minutes.
    pub(super) minutes: i64,
    /// The chosen start's epoch minute, which is not suggested again.
    pub(super) chosen_start: i64,
    /// Now, in epoch minutes; nothing earlier is suggested.
    pub(super) now: i64,
    /// The span of the meeting being edited, in epoch minutes.
    pub(super) original: Option<(i64, i64)>,
}

/// Up to [`SUGGESTION_LIMIT`] times of the chosen duration, on [`SUGGESTION_STEP_MINUTES`] steps
/// between [`SUGGESTION_DAY_START_MINUTE`] and [`SUGGESTION_DAY_END_MINUTE`] on the event's day
/// and the working days (Monday to Friday) up to [`SUGGESTION_DAYS_AHEAD`] days after it.
///
/// A time is suggested only where every required person and room that was answered is free
/// then, and an answer that stops part way through a time blocks it. Somebody whose server gave
/// no busy times blocks nothing and is counted, so a client can say how many could not be
/// checked; where nobody required or no room was answered at all, nothing is suggested, and
/// nothing is while any of them is still loading. Ranked by fewer not checked, then fewer busy
/// optional people, then earlier. Times are chosen so that none overlaps one chosen before it.
///
/// `None` where the search did not run (nobody to ask, a time longer than the day, somebody
/// still loading, nobody required or no room answered); `Some` holds what it found, which may
/// be nothing.
pub(super) fn suggestions(people: &[Candidate<'_>], ask: &Ask<'_>) -> Option<Vec<Suggestion>> {
    let must: Vec<&Candidate<'_>> = people
        .iter()
        .filter(|person| matches!(person.group, RowGroup::Required | RowGroup::Rooms))
        .collect();
    let duration = ask.minutes;
    let window = i64::from(SUGGESTION_DAY_END_MINUTE - SUGGESTION_DAY_START_MINUTE);
    if must.is_empty() || duration <= 0 || duration > window {
        return None;
    }
    let mut found: Vec<(u32, u32, i64, Suggestion, i64)> = Vec::new();
    let mut answered_anyone = false;
    let mut answered_a_must = false;
    for offset in 0..=i64::from(SUGGESTION_DAYS_AHEAD) {
        let day = ask.first_day + offset;
        if offset > 0 && mailcal_rules::calendar::days::weekday(day) >= 5 {
            continue;
        }
        let Some(bounds) = day_span(date_of(day), ask.zone) else {
            continue;
        };
        let known: Vec<(&Candidate<'_>, Knowledge)> = people
            .iter()
            .map(|person| (person, knowledge(person.held, bounds, ask.original)))
            .collect();
        if known.iter().any(|(person, known)| {
            matches!(person.group, RowGroup::Required | RowGroup::Rooms)
                && *known == Knowledge::Unasked
        }) {
            // Still being read: nothing is proposed from half an answer.
            return None;
        }
        answered_a_must |= known.iter().any(|(person, known)| {
            matches!(person.group, RowGroup::Required | RowGroup::Rooms)
                && matches!(known, Knowledge::Answered { .. })
        });
        let mut start = i64::from(SUGGESTION_DAY_START_MINUTE);
        while start + duration <= i64::from(SUGGESTION_DAY_END_MINUTE) {
            let (Some(from), Some(to)) = (
                wall_at(day, start).and_then(|wall| from_wall(wall, ask.zone)),
                wall_at(day, start + duration).and_then(|wall| from_wall(wall, ask.zone)),
            ) else {
                break;
            };
            let step = i64::from(SUGGESTION_STEP_MINUTES);
            if from >= ask.now
                && from != ask.chosen_start
                && let Some(suggestion) = judge(&known, (from, to), (start, duration), day, ask)
            {
                answered_anyone = true;
                found.push((
                    suggestion.not_checked,
                    suggestion.optional_busy,
                    from,
                    suggestion,
                    to,
                ));
            }
            start += step;
        }
    }
    if !answered_anyone {
        return answered_a_must.then(Vec::new);
    }
    found.sort_by_key(|(unchecked, busy, from, ..)| (*unchecked, *busy, *from));
    let mut chosen: Vec<(i64, i64, Suggestion)> = Vec::new();
    for (_, _, from, suggestion, to) in found {
        if chosen
            .iter()
            .all(|&(other_from, other_to, _)| to <= other_from || other_to <= from)
        {
            chosen.push((from, to, suggestion));
        }
        if chosen.len() == SUGGESTION_LIMIT {
            break;
        }
    }
    Some(
        chosen
            .into_iter()
            .map(|(_, _, suggestion)| suggestion)
            .collect(),
    )
}

/// The suggestion for `span` (epoch minutes), or `None` where somebody required is busy then or
/// nobody required could be checked.
fn judge(
    known: &[(&Candidate<'_>, Knowledge)],
    span: (i64, i64),
    wall: (i64, i64),
    day: i64,
    ask: &Ask<'_>,
) -> Option<Suggestion> {
    let (mut optional_busy, mut not_checked, mut checked) = (0, 0, 0);
    for (person, known) in known {
        match (person.group, within_day(known, span)) {
            (RowGroup::Required | RowGroup::Rooms, Span::Busy | Span::Partial) => return None,
            (RowGroup::Required | RowGroup::Rooms, Span::Free) => checked += 1,
            (_, Span::Unchecked | Span::Partial) if person.group != RowGroup::Organiser => {
                not_checked += 1;
            }
            (RowGroup::Optional, Span::Busy) => optional_busy += 1,
            _ => {}
        }
    }
    if checked == 0 {
        return None;
    }
    let (start, end) = (
        wall_at(day, wall.0)?,
        wall_at(day, (wall.0 + wall.1).min(DAY_MINUTES))?,
    );
    debug_assert_eq!(wall_day(&start), day);
    Some(Suggestion {
        start: wall_string(&start),
        end: wall_string(&end),
        day: i32::try_from(day - ask.shown_from).unwrap_or(i32::MAX),
        start_minutes: u32::try_from(wall.0).unwrap_or(0),
        end_minutes: u32::try_from(wall.0 + wall.1).unwrap_or(0),
        optional_busy,
        not_checked,
    })
}
