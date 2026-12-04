//! Small, locale-aware calendar date helpers.

use jiff::Timestamp;
use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

use super::cldr::{self, Shape};

/// What the calendar means by now: the clock, or a showcase run's pinned morning, so a capture
/// frames the same hours whatever time it is taken.
fn now() -> Timestamp {
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    if let Some(pinned) = crate::showcase::now() {
        return pinned;
    }
    Timestamp::now()
}

/// Now on the wall clock of `zone`, or of the system's zone when `None`. jiff reads only the
/// bundled tzdb, so the system's zone comes from the `time` crate, as everywhere else here.
fn wall_now(zone: Option<&str>) -> Option<PrimitiveDateTime> {
    let Some(zone) = zone else {
        return Some(local_wall(now().as_second()));
    };
    let now = now().in_tz(zone).ok()?;
    let month = Month::try_from(u8::try_from(now.month()).ok()?).ok()?;
    let date =
        Date::from_calendar_date(i32::from(now.year()), month, u8::try_from(now.day()).ok()?)
            .ok()?;
    let time = Time::from_hms(
        u8::try_from(now.hour()).ok()?,
        u8::try_from(now.minute()).ok()?,
        u8::try_from(now.second()).ok()?,
    )
    .ok()?;
    Some(PrimitiveDateTime::new(date, time))
}

/// `seconds` since the epoch on the system's wall clock, at the offset in force then.
pub(in crate::ui) fn local_wall(seconds: i64) -> PrimitiveDateTime {
    let utc = OffsetDateTime::from_unix_timestamp(seconds).unwrap_or(OffsetDateTime::UNIX_EPOCH);
    let local = UtcOffset::local_offset_at(utc).map_or(utc, |offset| utc.to_offset(offset));
    PrimitiveDateTime::new(local.date(), local.time())
}

pub(super) fn today() -> Date {
    now_wall().date()
}

pub(super) fn today_in(zone: &str) -> Date {
    now_in(zone).map_or_else(today, |(date, _)| date)
}

pub(super) fn now_in(zone: &str) -> Option<(Date, u32)> {
    let now = wall_now(Some(zone))?;
    Some((
        now.date(),
        u32::from(now.hour()) * 60 + u32::from(now.minute()),
    ))
}

pub(super) fn now_wall() -> PrimitiveDateTime {
    wall_now(None).unwrap_or_else(|| {
        let now = OffsetDateTime::now_utc();
        PrimitiveDateTime::new(now.date(), now.time())
    })
}

pub(in crate::ui) fn parse_date(value: &str) -> Option<Date> {
    let mut parts = value.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = Month::try_from(parts.next()?.parse::<u8>().ok()?).ok()?;
    let day = parts.next()?.parse().ok()?;
    (parts.next().is_none()).then_some(())?;
    Date::from_calendar_date(year, month, day).ok()
}

pub(super) fn parse_wall(value: &str) -> Option<PrimitiveDateTime> {
    let (date, clock) = value.split_once('T')?;
    let mut parts = clock.split(':');
    let hour = parts.next()?.parse().ok()?;
    let minute = parts.next()?.parse().ok()?;
    let second = parts.next().map_or(Some(0), |part| part.parse().ok())?;
    (parts.next().is_none()).then_some(())?;
    Some(PrimitiveDateTime::new(
        parse_date(date)?,
        Time::from_hms(hour, minute, second).ok()?,
    ))
}

pub(super) fn wall_string(value: PrimitiveDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        value.year(),
        u8::from(value.month()),
        value.day(),
        value.hour(),
        value.minute(),
        value.second()
    )
}

pub(super) fn add_days(date: Date, days: i64) -> Date {
    date.checked_add(Duration::days(days)).unwrap_or(date)
}

pub(super) fn weekday_short(date: Date) -> String {
    cldr::format(date, Shape::WeekdayShort)
        .unwrap_or_else(|| (date.weekday().number_days_from_monday() + 1).to_string())
}

pub(super) fn month_title(date: Date) -> String {
    cldr::format(date, Shape::MonthYear).unwrap_or_else(|| numeric_month(date))
}

pub(super) fn period_title(first: Date, last: Date) -> String {
    if first.year() == last.year() && first.month() == last.month() {
        return format!("{} {}", abbreviated_month(first), localized_year(first));
    }
    let first_month = abbreviated_month(first);
    let last_month = abbreviated_month(last);
    if first.year() == last.year() {
        return format!("{first_month} – {last_month} {}", localized_year(last));
    }
    format!(
        "{first_month} {} – {last_month} {}",
        localized_year(first),
        localized_year(last)
    )
}

/// The full name of an ISO weekday (Monday 1 … Sunday 7), in the app's language.
///
/// Stepped from a fixed date rather than looked up in a table, so the platform's own words are
/// what a repeat sentence reads; and so the anchor's own weekday never has to be asserted here.
pub(super) fn weekday_full(iso: u8) -> String {
    let Ok(anchor) = Date::from_calendar_date(2026, Month::January, 5) else {
        return iso.to_string();
    };
    let from_monday = i64::from(anchor.weekday().number_days_from_monday());
    let date = add_days(anchor, i64::from(iso.saturating_sub(1)) - from_monday);
    cldr::format(date, Shape::Weekday).unwrap_or_else(|| iso.to_string())
}

/// An ISO weekday's own abbreviation in the app's language, the sibling of [`weekday_full`].
///
/// The locale's abbreviation rather than the first letter of its name: several languages do not
/// abbreviate by truncating, so slicing a character off the full name produces a label that is
/// wrong in a way nobody reading English would notice.
pub(super) fn weekday_abbrev(iso: u8) -> String {
    let Ok(anchor) = Date::from_calendar_date(2026, Month::January, 5) else {
        return iso.to_string();
    };
    let from_monday = i64::from(anchor.weekday().number_days_from_monday());
    let date = add_days(anchor, i64::from(iso.saturating_sub(1)) - from_monday);
    cldr::format(date, Shape::WeekdayShort).unwrap_or_else(|| iso.to_string())
}

/// The full name of a month number (1–12), in the app's language. Standalone form, the one a
/// sentence names a month in rather than dates it with.
pub(super) fn month_full(month: u32) -> String {
    let named = u8::try_from(month)
        .ok()
        .and_then(|value| Month::try_from(value).ok())
        .and_then(|value| Date::from_calendar_date(2026, value, 1).ok())
        .and_then(|date| cldr::format(date, Shape::Month));
    named.unwrap_or_else(|| month.to_string())
}

/// A date in the locale's own short form: what a repeat sentence's "until" clause reads.
pub(in crate::ui) fn short_date(date: Date) -> String {
    cldr::format(date, Shape::Short).unwrap_or_else(|| date.to_string())
}

fn abbreviated_month(date: Date) -> String {
    cldr::format(date, Shape::MonthShort)
        .unwrap_or_else(|| format!("{:02}", u8::from(date.month())))
}

fn localized_year(date: Date) -> String {
    cldr::format(date, Shape::Year).unwrap_or_else(|| date.year().to_string())
}

fn numeric_month(date: Date) -> String {
    format!("{:04}-{:02}", date.year(), u8::from(date.month()))
}

pub(super) fn date_heading(date: Date) -> String {
    format!("{} {}", weekday_short(date), date.day())
}

pub(in crate::ui) fn clock(minutes: u32, use_24_hour: bool) -> String {
    let full = full_clock(minutes, use_24_hour);
    if use_24_hour || !minutes.is_multiple_of(60) {
        full
    } else {
        full.replacen(":00", "", 1)
    }
}

/// [`clock`] with the minutes always written, `2:00 PM`: what every client's mail prints, so a
/// quoted time keeps its minutes whichever client wrote it.
pub(in crate::ui) fn full_clock(minutes: u32, use_24_hour: bool) -> String {
    let hour = minutes / 60;
    let minute = minutes % 60;
    if use_24_hour {
        format!("{hour:02}:{minute:02}")
    } else {
        let suffix = meridiem(hour >= 12);
        let display_hour = match hour % 12 {
            0 => 12,
            value => value,
        };
        format!("{display_hour}:{minute:02} {suffix}")
    }
}

/// What a 12-hour clock says after the time, before noon or from it.
pub(in crate::ui) fn meridiem(afternoon: bool) -> &'static str {
    if afternoon { "PM" } else { "AM" }
}

pub(super) fn local_date_time(raw: &str, zone: &str, use_24_hour: bool) -> String {
    date_time(raw, zone, " · ", &|minutes| clock(minutes, use_24_hour))
}

/// An engine timestamp as its date, `separator`, and `time_of` its minutes past midnight: an
/// instant in `zone`, a floating wall-clock as it stands, anything else as its leading date.
pub(in crate::ui) fn date_time(
    raw: &str,
    zone: &str,
    separator: &str,
    time_of: &dyn Fn(u32) -> String,
) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if raw.ends_with('Z')
        && let Ok(instant) = raw.parse::<Timestamp>()
        && let Ok(value) = instant.in_tz(zone)
    {
        let minutes = u32::try_from(value.hour()).unwrap_or(0) * 60
            + u32::try_from(value.minute()).unwrap_or(0);
        return format!(
            "{:04}-{:02}-{:02}{separator}{}",
            value.year(),
            value.month(),
            value.day(),
            time_of(minutes)
        );
    }
    if let Some(value) = raw
        .strip_suffix('Z')
        .and_then(parse_wall)
        .or_else(|| parse_wall(raw))
    {
        let minutes = u32::from(value.hour()) * 60 + u32::from(value.minute());
        return format!("{}{separator}{}", value.date(), time_of(minutes));
    }
    raw.get(..10).unwrap_or(raw).to_owned()
}

/// A UTC RFC 3339 instant as a wall-clock date and minutes-from-midnight in `zone`.
///
/// The core ships no display tzdata and emits instants (`docs/timestamps.md`), so every surface
/// that shows one converts here rather than carrying its own arithmetic. `None` when the instant
/// or the zone will not parse; a caller then draws what it was given rather than inventing a time.
pub(in crate::ui) fn instant_in(raw: &str, zone: &str) -> Option<(Date, u32)> {
    let instant = raw.parse::<Timestamp>().ok()?.in_tz(zone).ok()?;
    let year = i32::from(instant.year());
    let month = Month::try_from(u8::try_from(instant.month()).ok()?).ok()?;
    let day = u8::try_from(instant.day()).ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    let hour = u32::try_from(instant.hour()).ok()?;
    let minute = u32::try_from(instant.minute()).ok()?;
    Some((date, hour * 60 + minute))
}

/// A date written out in full in the app's language: "Thursday, 3 December 2026".
///
/// The long form rather than the short one: this is the line a person reads before agreeing to a
/// meeting, and `20-08-2026` is the form that gets misread as a different day.
pub(in crate::ui) fn long_date(date: Date) -> String {
    cldr::format(date, Shape::Long).unwrap_or_else(|| date.to_string())
}

/// A day as a button says it, in the app's language: "Thu, 3 Dec 2026".
pub(super) fn medium_date(date: Date) -> String {
    cldr::format(date, Shape::Medium).unwrap_or_else(|| date.to_string())
}

pub(super) fn date_from_wall(value: &str) -> Option<Date> {
    value
        .split_once('T')
        .map_or_else(|| parse_date(value), |(date, _)| parse_date(date))
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::{
        Shape, add_days, clock, local_date_time, month_full, month_title, parse_date, parse_wall,
        period_title, wall_string, weekday_full, weekday_short,
    };

    #[test]
    fn iso_dates_and_wall_clocks_round_trip_without_a_timezone_conversion() {
        let wall = parse_wall("2026-07-21T10:15:30").expect("valid wall clock");
        assert_eq!(wall_string(wall), "2026-07-21T10:15:30");
        assert_eq!(parse_date("2026-02-30"), None);
    }

    #[test]
    fn period_titles_use_the_languages_abbreviated_months() {
        let first = Date::from_calendar_date(2026, Month::June, 29).unwrap();
        let last = Date::from_calendar_date(2026, Month::July, 5).unwrap();
        assert_eq!(
            period_title(first, last),
            format!(
                "{} – {} {}",
                cldr(first, Shape::MonthShort),
                cldr(last, Shape::MonthShort),
                cldr(last, Shape::Year)
            )
        );
    }

    #[test]
    fn weekday_names_are_the_languages_own_and_counted_from_monday() {
        // Indexed from the wrong end this renames every day of the week and still reads like a
        // real sentence, so the whole week is walked rather than one sample: the anchor's own
        // weekday is read from `time` rather than asserted, so no date here has to be trusted.
        let anchor = Date::from_calendar_date(2026, Month::January, 5).unwrap();
        for offset in 0..7 {
            let date = add_days(anchor, offset);
            let iso = date.weekday().number_days_from_monday() + 1;
            assert_eq!(weekday_full(iso), cldr(date, Shape::Weekday));
        }
    }

    #[test]
    fn month_names_are_the_languages_own_standalone_form() {
        for month in 1..=12u32 {
            let date = Date::from_calendar_date(
                2026,
                Month::try_from(u8::try_from(month).unwrap()).unwrap(),
                1,
            )
            .unwrap();
            assert_eq!(month_full(month), cldr(date, Shape::Month));
        }
    }

    #[test]
    fn headings_and_month_titles_use_the_apps_language() {
        let date = Date::from_calendar_date(2026, Month::July, 20).unwrap();
        assert_eq!(weekday_short(date), cldr(date, Shape::WeekdayShort));
        assert_eq!(month_title(date), cldr(date, Shape::MonthYear));
    }

    #[test]
    fn clock_format_has_identical_bucket_decisions() {
        assert_eq!(clock(0, true), "00:00");
        assert_eq!(clock(0, false), "12 AM");
        assert_eq!(clock(13 * 60 + 5, false), "1:05 PM");
    }

    #[test]
    fn utc_agenda_instants_are_localized_but_floating_clocks_are_not() {
        assert_eq!(
            local_date_time("2026-07-21T12:05:00Z", "Europe/Amsterdam", true),
            "2026-07-21 · 14:05"
        );
        assert_eq!(
            local_date_time("2026-07-21T13:05:00", "Europe/Amsterdam", false),
            "2026-07-21 · 1:05 PM"
        );
    }

    fn cldr(date: Date, shape: Shape) -> String {
        super::cldr::format(date, shape).unwrap()
    }
}
