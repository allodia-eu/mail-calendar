//! The scheduling assistant: other people's and rooms' busy times beside the meeting being
//! organised, projected from what the session holds.
//!
//! Pure and unit-free, like the calendar grid: a block is a day column and wall-clock minutes, so
//! a client multiplies by its own hour width. Three rules are decided here once.
//!
//! * **Unknown is never free.** A person whose server did not answer is an unknown row; a stretch
//!   of a shown day outside the window the server answered for is a block of
//!   [`BlockKind::NoInformation`].
//! * **One strength order** decides what is drawn where periods overlap ([`BlockKind::strength`]):
//!   out of office, busy, unavailable, tentative, working elsewhere.
//! * **One rule for free**: somebody is free over a stretch only when an answer covers all of it
//!   and no period but working elsewhere lies inside it. [`SchedulingGrid::everyone_free`] and the
//!   [`suggestions`](SchedulingGrid::suggestions) both ask it.

use engine_api::{CalendarDate, LocalDateTime, TimeZoneId, UtcDateTime, is_supported_zone};
use mailcal_rules::avatar::{
    Avatar, {self},
};

use crate::calendar::{days::iso_week, grid::GridDay};

mod instants;
mod knowledge;
mod suggest;

use instants::{
    DAY_MINUTES, date_of, day_span, floor, from_wall, number_of, wall_day, wall_of_day,
};
pub use knowledge::{Block, BlockKind, Held, UnknownReason};
use knowledge::{Knowledge, day_blocks, knowledge};
use suggest::{Ask, Candidate, Span};
pub use suggest::{
    SUGGESTION_DAY_END_MINUTE, SUGGESTION_DAY_START_MINUTE, SUGGESTION_DAYS_AHEAD,
    SUGGESTION_LIMIT, SUGGESTION_STEP_MINUTES, Suggestion,
};

/// Which group of the grid a row sits in, in drawing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowGroup {
    /// The person organising: the account's own address.
    Organiser,
    /// A required invitee.
    Required,
    /// An optional invitee.
    Optional,
    /// A room.
    Rooms,
}

/// Why the account cannot show busy times at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotOffered {
    /// The server offers no way to ask.
    ServerCannot,
    /// The account was found, when asked, unable to answer (a personal Microsoft account).
    AccountCannot,
}

/// Whether busy times can be shown at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// The account can be asked.
    Offered,
    /// It cannot: every row would be unknown, so none is drawn.
    NotOffered(NotOffered),
}

/// The span the meeting occupies, as the client's editor holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    /// A timed event: wall clocks in the editor's zone.
    Timed {
        /// The start.
        start: LocalDateTime,
        /// The end, after the start.
        end: LocalDateTime,
    },
    /// An all-day event: its first day and the day after its last (the end is exclusive).
    AllDay {
        /// The first day.
        first: CalendarDate,
        /// The day after the last.
        end: CalendarDate,
    },
}

/// One person or room, with what the session holds of their busy times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// The calendar address.
    pub address: String,
    /// The name the person typed or the server gave.
    pub given_name: Option<String>,
    /// The name the people index knows them by; wins over the given one.
    pub indexed_name: Option<String>,
    /// A photo on disk, when one is known.
    pub image_path: Option<String>,
    /// The group the row sits in.
    pub group: RowGroup,
    /// The answers held for them.
    pub held: Vec<Held>,
}

/// What the projection reads.
#[derive(Debug, Clone)]
pub struct Input<'a> {
    /// The editor's zone: days, minutes and suggestions are its wall clock.
    pub zone: &'a TimeZoneId,
    /// Whether the account can be asked.
    pub offer: Offer,
    /// The span the meeting occupies.
    pub chosen: Chosen,
    /// The first day the client's timeline shows.
    pub first_day: CalendarDate,
    /// How many days it shows.
    pub day_count: u32,
    /// The instant now; nothing earlier is suggested.
    pub now: UtcDateTime,
    /// The time the meeting being edited had when it was opened, where it is an existing one:
    /// a busy period of exactly that span is the meeting itself, drawn as such and never a clash.
    pub original: Option<(LocalDateTime, LocalDateTime)>,
    /// Everybody on the grid, in drawing order.
    pub people: &'a [Person],
}

/// What a row says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowState {
    /// The answer is being asked for.
    Loading,
    /// The server answered: what is drawn across the shown days. Time with no block is free,
    /// inside the window answered for; everything else is a block of no information.
    Answered {
        /// The blocks, by day then time.
        blocks: Vec<Block>,
    },
    /// The server gave no busy times: nothing is drawn, and the person is not free.
    Unknown {
        /// Why, for the client to word.
        reason: UnknownReason,
    },
}

/// One row of the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The calendar address.
    pub address: String,
    /// The name to show, where one is known.
    pub name: Option<String>,
    /// The avatar.
    pub avatar: Avatar,
    /// The group.
    pub group: RowGroup,
    /// What the row says.
    pub state: RowState,
}

/// The span the meeting occupies, as columns and wall-clock minutes. A day is an index into
/// [`SchedulingGrid::days`], and is negative or past the last where the day is not shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChosenSpan {
    /// The start's day column.
    pub start_day: i32,
    /// Where it starts, in minutes from midnight.
    pub start_minutes: u32,
    /// The end's day column; an end on a midnight belongs to the day before, at 1440.
    pub end_day: i32,
    /// Where it ends.
    pub end_minutes: u32,
}

/// Everything the scheduling assistant draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulingGrid {
    /// Whether the account can be asked at all.
    pub offer: Offer,
    /// The day columns, left to right.
    pub days: Vec<GridDay>,
    /// The rows, grouped organiser, required, optional, rooms; none when not offered.
    pub rows: Vec<Row>,
    /// The meeting's span.
    pub chosen: ChosenSpan,
    /// Where the timeline opens, in minutes into the chosen start's day: the start of the working
    /// day, or an hour before a meeting that starts earlier. A client puts it at the left edge and
    /// scrolls further only when the meeting's end would otherwise be out of view.
    pub opens_at_minutes: u32,
    /// Whether every required person and every room is free over it: `Some(false)` as soon as
    /// one is known to be busy, `Some(true)` only when each was answered over all of it and is
    /// free, `None` otherwise (loading, unknown, or nobody to ask).
    pub everyone_free: Option<bool>,
    /// Up to five times that suit; none for an all-day event.
    pub suggestions: Vec<Suggestion>,
    /// Whether the search for times ran and found none: `false` while any required person or
    /// room is loading, when none was answered, for an all-day event and where the account
    /// cannot be asked. The one place a client may say no time was found.
    pub no_time_found: bool,
    /// The IANA zone everything is in.
    pub timezone: String,
}

/// Projects `input` into what the assistant draws.
#[must_use]
pub fn project(input: &Input<'_>) -> SchedulingGrid {
    let utc = TimeZoneId::utc();
    let zone = if is_supported_zone(input.zone) {
        input.zone
    } else {
        &utc
    };
    let first = number_of(input.first_day);
    let days: Vec<GridDay> = (0..i64::from(input.day_count))
        .map(|step| {
            let date = date_of(first + step);
            GridDay {
                date: date.to_string(),
                week: iso_week(first + step),
            }
        })
        .collect();
    let shape = Shape::of(input.chosen, first);
    let span = shape.span(zone);
    let original = input
        .original
        .and_then(|(start, end)| Some((from_wall(start, zone)?, from_wall(end, zone)?)));
    let rows = match input.offer {
        Offer::Offered => rows(input, zone, first, &shape, original),
        Offer::NotOffered(_) => Vec::new(),
    };
    let everyone_free = match (input.offer, span) {
        (Offer::Offered, Some(span)) => everyone_free(input, zone, &shape, span, original),
        _ => None,
    };
    let searched = match (input.offer, &input.chosen, span) {
        (Offer::Offered, Chosen::Timed { start, end }, Some(span)) => {
            suggestions(input, zone, first, (start, end), (span.0, original))
        }
        _ => None,
    };
    let no_time_found = searched.as_ref().is_some_and(Vec::is_empty);
    let suggestions = searched.unwrap_or_default();
    SchedulingGrid {
        offer: input.offer,
        days,
        rows,
        chosen: shape.chosen,
        opens_at_minutes: opens_at(&input.chosen, shape.chosen.start_minutes),
        everyone_free,
        suggestions,
        no_time_found,
        timezone: zone.as_str().to_owned(),
    }
}

/// Where the working day starts, in minutes from midnight: where the timeline opens.
const WORKDAY_START_MINUTES: u32 = 8 * 60;

/// Where the timeline opens on the meeting's first day: the working day's start, or an hour
/// before a timed meeting that starts earlier.
fn opens_at(chosen: &Chosen, start_minutes: u32) -> u32 {
    match chosen {
        Chosen::Timed { .. } => WORKDAY_START_MINUTES.min(start_minutes.saturating_sub(60)),
        Chosen::AllDay { .. } => WORKDAY_START_MINUTES,
    }
}

/// Where the meeting sits: its columns, and the civil days it touches.
struct Shape {
    chosen: ChosenSpan,
    /// The first and last civil day number it touches.
    days: (i64, i64),
    input: Chosen,
}

impl Shape {
    fn of(chosen: Chosen, first: i64) -> Self {
        let column = |day: i64| i32::try_from(day - first).unwrap_or(i32::MAX);
        let (start_day, start_minutes, mut end_day, mut end_minutes) = match chosen {
            Chosen::Timed { start, end } => (
                wall_day(&start),
                wall_of_day(&start),
                wall_day(&end),
                wall_of_day(&end),
            ),
            Chosen::AllDay { first, end } => (
                number_of(first),
                0,
                number_of(end).max(number_of(first) + 1) - 1,
                DAY_MINUTES,
            ),
        };
        if end_minutes == 0 && end_day > start_day {
            end_day -= 1;
            end_minutes = DAY_MINUTES;
        }
        Self {
            chosen: ChosenSpan {
                start_day: column(start_day),
                start_minutes: u32::try_from(start_minutes).unwrap_or(0),
                end_day: column(end_day),
                end_minutes: u32::try_from(end_minutes).unwrap_or(0),
            },
            days: (start_day, end_day),
            input: chosen,
        }
    }

    /// The span in epoch minutes, `None` where the zone cannot place it.
    fn span(&self, zone: &TimeZoneId) -> Option<(i64, i64)> {
        match self.input {
            Chosen::Timed { start, end } => {
                let (from, to) = (from_wall(start, zone)?, from_wall(end, zone)?);
                (from < to).then_some((from, to))
            }
            Chosen::AllDay { .. } => Some((
                day_span(date_of(self.days.0), zone)?.0,
                day_span(date_of(self.days.1), zone)?.1,
            )),
        }
    }
}

fn rows(
    input: &Input<'_>,
    zone: &TimeZoneId,
    first: i64,
    shape: &Shape,
    original: Option<(i64, i64)>,
) -> Vec<Row> {
    let mut people: Vec<&Person> = input.people.iter().collect();
    people.sort_by_key(|person| person.group);
    people
        .into_iter()
        .map(|person| {
            let name = person
                .indexed_name
                .clone()
                .or_else(|| person.given_name.clone())
                .filter(|name| !name.trim().is_empty());
            Row {
                address: person.address.clone(),
                avatar: avatar::resolve(
                    name.as_deref().unwrap_or(""),
                    &person.address,
                    person.image_path.clone(),
                ),
                name,
                group: person.group,
                state: state(person, zone, (first, input.day_count), shape, original),
            }
        })
        .collect()
}

fn state(
    person: &Person,
    zone: &TimeZoneId,
    (first, day_count): (i64, u32),
    shape: &Shape,
    original: Option<(i64, i64)>,
) -> RowState {
    let mut unknown = None;
    for day in shape.days.0..=shape.days.1 {
        let Some(bounds) = day_span(date_of(day), zone) else {
            return RowState::Unknown {
                reason: UnknownReason::NotAnswered,
            };
        };
        match knowledge(&person.held, bounds, original) {
            Knowledge::Unasked => return RowState::Loading,
            Knowledge::Unknown(reason) => unknown = unknown.or(Some(reason)),
            Knowledge::Answered { .. } => {}
        }
    }
    if let Some(reason) = unknown {
        return RowState::Unknown { reason };
    }
    let mut blocks = Vec::new();
    for column in 0..day_count {
        let Some(bounds) = day_span(date_of(first + i64::from(column)), zone) else {
            continue;
        };
        blocks.extend(day_blocks(
            &knowledge(&person.held, bounds, original),
            column,
            bounds,
            zone,
        ));
    }
    RowState::Answered { blocks }
}

fn everyone_free(
    input: &Input<'_>,
    zone: &TimeZoneId,
    shape: &Shape,
    span: (i64, i64),
    original: Option<(i64, i64)>,
) -> Option<bool> {
    let mut unchecked = false;
    let mut asked = false;
    for person in input
        .people
        .iter()
        .filter(|person| matches!(person.group, RowGroup::Required | RowGroup::Rooms))
    {
        asked = true;
        match suggest::over(&person.held, span, zone, shape.days, original) {
            Span::Busy => return Some(false),
            Span::Unchecked | Span::Partial => unchecked = true,
            Span::Free => {}
        }
    }
    (asked && !unchecked).then_some(true)
}

fn suggestions(
    input: &Input<'_>,
    zone: &TimeZoneId,
    first: i64,
    (start, end): (&LocalDateTime, &LocalDateTime),
    (chosen_start, original): (i64, Option<(i64, i64)>),
) -> Option<Vec<Suggestion>> {
    let people: Vec<Candidate<'_>> = input
        .people
        .iter()
        .map(|person| Candidate {
            group: person.group,
            held: &person.held,
        })
        .collect();
    let minutes =
        (wall_day(end) - wall_day(start)) * DAY_MINUTES + wall_of_day(end) - wall_of_day(start);
    suggest::suggestions(
        &people,
        &Ask {
            zone,
            first_day: wall_day(start),
            shown_from: first,
            minutes,
            chosen_start,
            now: floor(input.now),
            original,
        },
    )
}

#[cfg(test)]
mod tests;
