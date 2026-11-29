//! Between the days and times the form shows and the instants a reply's window holds
//! (`docs/automatic-replies.md` rule 7): a day and a time on the person's display zone's wall
//! clock. A time the clock skips that day is the moment after the gap, and a time it shows twice
//! is the first of the two, as the calendar resolves a wall clock.

use std::time::Duration;

use engine_api::{
    CalendarDate, CalendarDateTime, LocalDateTime, TimeZoneId, UtcDateTime, resolve_instant_in,
    to_local,
};

/// A time of day, to the minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Clock {
    hour: u8,
    minute: u8,
}

/// A `YYYY-MM-DD` day, or `None` when it is not one.
pub(super) fn parse_day(text: &str) -> Option<CalendarDate> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    CalendarDate::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?).ok()
}

/// An `HH:MM` time on the 24-hour clock, or `None` when it is not one.
pub(super) fn parse_time(text: &str) -> Option<Clock> {
    let (hour, minute) = text.split_once(':')?;
    if hour.len() != 2 || minute.len() != 2 {
        return None;
    }
    let (hour, minute): (u8, u8) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some(Clock { hour, minute })
}

/// `day` as `YYYY-MM-DD`.
pub(super) fn day_text(day: CalendarDate) -> String {
    format!("{:04}-{:02}-{:02}", day.year(), day.month(), day.day())
}

/// `clock` as `HH:MM`.
pub(super) fn time_text(clock: Clock) -> String {
    format!("{:02}:{:02}", clock.hour, clock.minute)
}

/// The instant `clock` on `day` shows in `zone`.
pub(super) fn instant(day: CalendarDate, clock: Clock, zone: &TimeZoneId) -> Option<UtcDateTime> {
    let local = LocalDateTime::new(
        day.year(),
        day.month(),
        day.day(),
        clock.hour,
        clock.minute,
        0,
    )
    .ok()?;
    let value = CalendarDateTime::Zoned {
        local,
        zone: zone.clone(),
    };
    resolve_instant_in(&value, zone).ok()
}

/// The day and time `at` shows in `zone`, to the minute.
pub(super) fn shown(at: UtcDateTime, zone: &TimeZoneId) -> Option<(CalendarDate, Clock)> {
    let local = to_local(at, zone).ok()?;
    let day = CalendarDate::new(local.year(), local.month(), local.day()).ok()?;
    Some((
        day,
        Clock {
            hour: local.hour(),
            minute: local.minute(),
        },
    ))
}

fn as_time(at: UtcDateTime) -> Option<time::PrimitiveDateTime> {
    let date = time::Date::from_calendar_date(
        at.year(),
        time::Month::try_from(at.month()).ok()?,
        at.day(),
    )
    .ok()?;
    let clock =
        time::Time::from_hms_nano(at.hour(), at.minute(), at.second(), at.nanosecond()).ok()?;
    Some(time::PrimitiveDateTime::new(date, clock))
}

/// How long from `now` until `at`; nothing when `at` is not after `now`.
pub(super) fn until(now: UtcDateTime, at: UtcDateTime) -> Option<Duration> {
    let span = as_time(at)? - as_time(now)?;
    Duration::try_from(span).ok().filter(|span| !span.is_zero())
}
