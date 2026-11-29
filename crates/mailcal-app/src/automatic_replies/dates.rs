//! Between the whole days the form shows and the instants a reply's window holds
//! (`docs/automatic-replies.md` rule 7): a first day starts at local midnight in the person's
//! zone, and a last day ends at the local midnight after it, whatever length the day has.

use std::time::Duration;

use engine_api::{CalendarDate, LocalDateTime, TimeZoneId, UtcDateTime, day_bounds_utc, to_local};

/// A `YYYY-MM-DD` day, or `None` when it is not one.
pub(super) fn parse_day(text: &str) -> Option<CalendarDate> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    CalendarDate::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?).ok()
}

/// `day` as `YYYY-MM-DD`.
pub(super) fn day_text(day: CalendarDate) -> String {
    format!("{:04}-{:02}-{:02}", day.year(), day.month(), day.day())
}

/// The first instant of `day` in `zone`: its local midnight.
pub(super) fn start_of(day: CalendarDate, zone: &TimeZoneId) -> Option<UtcDateTime> {
    Some(day_bounds_utc(day, zone).ok()?.start())
}

/// The first instant after `day` in `zone`: the local midnight that ends it.
pub(super) fn end_of(day: CalendarDate, zone: &TimeZoneId) -> Option<UtcDateTime> {
    Some(day_bounds_utc(day, zone).ok()?.end())
}

fn date_of(local: LocalDateTime) -> Option<CalendarDate> {
    CalendarDate::new(local.year(), local.month(), local.day()).ok()
}

/// Whether `at` is where its day starts in `zone`: midnight, or the first hour of a day whose
/// clock moves on at midnight (as Chile's and Cuba's do).
fn starts_day(at: UtcDateTime, local: LocalDateTime, zone: &TimeZoneId) -> bool {
    date_of(local).and_then(|day| start_of(day, zone)) == Some(at)
}

fn time_text(local: LocalDateTime) -> String {
    format!("{:02}:{:02}", local.hour(), local.minute())
}

/// A start as the form shows it: the day it falls on in `zone`, and its time where it is not
/// that day's midnight.
pub(super) fn start_shown(at: UtcDateTime, zone: &TimeZoneId) -> (Option<String>, Option<String>) {
    let Ok(local) = to_local(at, zone) else {
        return (None, None);
    };
    let time = (!starts_day(at, local, zone)).then(|| time_text(local));
    (date_of(local).map(day_text), time)
}

/// An end as the form shows it: the last day the reply is sent on, the day before an end at
/// midnight, and the end's time where it is not midnight.
pub(super) fn end_shown(at: UtcDateTime, zone: &TimeZoneId) -> (Option<String>, Option<String>) {
    let Ok(local) = to_local(at, zone) else {
        return (None, None);
    };
    let date = date_of(local);
    if starts_day(at, local, zone) {
        return (
            date.and_then(|d| d.checked_add_days(-1)).map(day_text),
            None,
        );
    }
    (date.map(day_text), Some(time_text(local)))
}

/// The day an instant falls on in `zone`, as the form shows a start.
pub(super) fn start_day(at: UtcDateTime, zone: &TimeZoneId) -> Option<String> {
    start_shown(at, zone).0
}

/// The last day an end leaves the reply sent on, as the form shows it.
pub(super) fn end_day(at: UtcDateTime, zone: &TimeZoneId) -> Option<String> {
    end_shown(at, zone).0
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
