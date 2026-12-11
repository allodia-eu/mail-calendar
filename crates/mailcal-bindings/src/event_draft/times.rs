//! The wall-clock arithmetic of a draft: a day and minutes since midnight, never an instant.

use time::{Date, Duration, Month, PrimitiveDateTime, Time};

/// Minutes in a day.
pub(super) const DAY: u32 = 1440;
/// The step the time choices are offered in.
pub(super) const STEP: u32 = 30;
/// How long a new event lasts unless drawn otherwise, and what a timed event regains when it
/// stops being all day with no time to go back to.
pub(super) const HOUR: u32 = 60;

/// A `YYYY-MM-DD` day.
pub(super) fn date(value: &str) -> Option<Date> {
    let mut parts = value.trim().split('-');
    let year = parts.next()?.parse().ok()?;
    let month = Month::try_from(parts.next()?.parse::<u8>().ok()?).ok()?;
    let day = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Date::from_calendar_date(year, month, day).ok()
}

pub(super) fn date_string(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// `minutes` past midnight on `date`; `1440` and beyond run into the days after.
pub(super) fn at(date: Date, minutes: u32) -> PrimitiveDateTime {
    PrimitiveDateTime::new(date, Time::MIDNIGHT) + Duration::minutes(i64::from(minutes))
}

/// The day and minutes since midnight of `at`.
pub(super) fn split(at: PrimitiveDateTime) -> (Date, u32) {
    (
        at.date(),
        u32::from(at.hour()) * 60 + u32::from(at.minute()),
    )
}

/// The wall clock an intent carries: `2026-12-10T19:15:00`.
pub(super) fn wall(at: PrimitiveDateTime) -> String {
    format!(
        "{}T{:02}:{:02}:00",
        date_string(at.date()),
        at.hour(),
        at.minute()
    )
}

/// A wall clock as the core's `EventDetail` gives one, `2026-12-10T19:15:00` or `2026-12-10`.
pub(super) fn parse_wall(value: &str) -> Option<PrimitiveDateTime> {
    let value = value.trim();
    let (day, clock) = value.split_once('T').unwrap_or((value, "00:00:00"));
    let day = date(day)?;
    let mut parts = clock.split(':');
    let hour: u8 = parts.next()?.parse().ok()?;
    let minute: u8 = parts.next().unwrap_or("0").parse().ok()?;
    let second: u8 = parts
        .next()
        .map_or(Some(0), |second| second.get(..2)?.parse().ok())?;
    Some(PrimitiveDateTime::new(
        day,
        Time::from_hms(hour, minute, second).ok()?,
    ))
}

/// Whole minutes from `from` to `to`, negative when `to` is earlier.
pub(super) fn minutes_between(from: PrimitiveDateTime, to: PrimitiveDateTime) -> i64 {
    (to - from).whole_minutes()
}

/// `minutes` rounded up to the next whole hour, as the New event button starts an event.
pub(super) const fn next_hour(minutes: u32) -> u32 {
    (minutes / HOUR + 1) * HOUR
}
