//! Time arithmetic of the scheduling projection: instants as whole minutes from the epoch, the
//! minutes a local day covers, and the wall clock a minute shows as.
//!
//! Everything inside the projection is in epoch minutes. A day is as long as the zone makes it
//! (23 or 25 hours across a DST change); what a client draws is the wall clock, so a block is cut
//! on the wall-clock minute and every day is 1440 minutes tall.

use engine_api::{
    CalendarDate, CalendarDateTime, LocalDateTime, TimeZoneId, UtcDateTime, day_bounds_utc,
    resolve_instant_in, to_local,
};
use mailcal_rules::calendar::days::{date_at, day_number, from_civil};

/// Minutes in a day column.
pub(super) const DAY_MINUTES: i64 = 24 * 60;

/// Whole minutes from the epoch of `at`, rounded down.
pub(super) fn floor(at: UtcDateTime) -> i64 {
    from_civil(at.year(), at.month(), at.day()) * DAY_MINUTES
        + i64::from(at.hour()) * 60
        + i64::from(at.minute())
}

/// Whole minutes from the epoch of `at`, rounded up.
pub(super) fn ceil(at: UtcDateTime) -> i64 {
    floor(at) + i64::from(at.second() > 0 || at.nanosecond() > 0)
}

/// The instant `minutes` from the epoch.
pub(super) fn instant(minutes: i64) -> Option<UtcDateTime> {
    let date = date_at(minutes.div_euclid(DAY_MINUTES));
    let of_day = minutes.rem_euclid(DAY_MINUTES);
    UtcDateTime::new(
        date.year(),
        date.month(),
        date.day(),
        u8::try_from(of_day / 60).ok()?,
        u8::try_from(of_day % 60).ok()?,
        0,
    )
    .ok()
}

/// The epoch minutes `date` covers in `zone`: `[local midnight, next local midnight)`.
pub(super) fn day_span(date: CalendarDate, zone: &TimeZoneId) -> Option<(i64, i64)> {
    let bounds = day_bounds_utc(date, zone).ok()?;
    Some((floor(bounds.start()), floor(bounds.end())))
}

/// The wall clock of the epoch minute `minutes` in `zone`.
pub(super) fn local(minutes: i64, zone: &TimeZoneId) -> Option<LocalDateTime> {
    to_local(instant(minutes)?, zone).ok()
}

/// The wall-clock minute of the day at epoch minute `minutes`; the end of a day, which is the
/// next midnight, is 1440.
pub(super) fn wall_minute(minutes: i64, day_end: i64, zone: &TimeZoneId) -> Option<i64> {
    if minutes >= day_end {
        return Some(DAY_MINUTES);
    }
    let at = local(minutes, zone)?;
    Some(i64::from(at.hour()) * 60 + i64::from(at.minute()))
}

/// The epoch minute a wall clock is, in `zone`.
pub(super) fn from_wall(wall: LocalDateTime, zone: &TimeZoneId) -> Option<i64> {
    resolve_instant_in(&CalendarDateTime::Floating(wall), zone)
        .ok()
        .map(floor)
}

/// The civil day number of a wall clock.
pub(super) fn wall_day(wall: &LocalDateTime) -> i64 {
    from_civil(wall.year(), wall.month(), wall.day())
}

/// The wall-clock minute of the day of `wall`.
pub(super) fn wall_of_day(wall: &LocalDateTime) -> i64 {
    i64::from(wall.hour()) * 60 + i64::from(wall.minute())
}

/// The wall clock of `minute` on the civil day `day`.
pub(super) fn wall_at(day: i64, minute: i64) -> Option<LocalDateTime> {
    let date = date_at(day);
    LocalDateTime::new(
        date.year(),
        date.month(),
        date.day(),
        u8::try_from(minute / 60).ok()?,
        u8::try_from(minute % 60).ok()?,
        0,
    )
    .ok()
}

/// The date of civil day number `day`.
pub(super) fn date_of(day: i64) -> CalendarDate {
    date_at(day)
}

/// The civil day number of `date`.
pub(super) fn number_of(date: CalendarDate) -> i64 {
    day_number(date)
}

/// A wall clock as `YYYY-MM-DDTHH:MM:SS`, the form an event's start takes beside its zone.
pub(super) fn wall_string(wall: &LocalDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        wall.year(),
        wall.month(),
        wall.day(),
        wall.hour(),
        wall.minute(),
        wall.second()
    )
}
