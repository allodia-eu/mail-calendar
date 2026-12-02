use time::{Date, Month};

use super::When;

fn day(value: u8) -> Date {
    Date::from_calendar_date(2026, Month::December, value).unwrap()
}

#[test]
fn moving_the_start_takes_the_end_along() {
    let mut when = When::parse("2026-12-03T14:30:00", "2026-12-03T15:15:00", false).unwrap();
    when.set_start_minutes(16 * 60);
    assert_eq!(when.start_value(), "2026-12-03T16:00:00");
    assert_eq!(when.end_value(), "2026-12-03T16:45:00");
    when.set_start_day(day(5));
    assert_eq!(when.start_value(), "2026-12-05T16:00:00");
    assert_eq!(when.end_value(), "2026-12-05T16:45:00");
}

#[test]
fn moving_the_end_leaves_the_start() {
    let mut when = When::parse("2026-12-03T14:30:00", "2026-12-03T15:30:00", false).unwrap();
    when.set_end_minutes(17 * 60);
    when.set_end_day(day(4));
    assert_eq!(when.start_value(), "2026-12-03T14:30:00");
    assert_eq!(when.end_value(), "2026-12-04T17:00:00");
}

#[test]
fn all_day_writes_days_and_keeps_the_times_for_later() {
    let mut when = When::parse("2026-12-03T14:30:00", "2026-12-03T15:30:00", false).unwrap();
    when.set_all_day(true);
    assert_eq!(
        (when.start_value(), when.end_value()),
        ("2026-12-03".to_owned(), "2026-12-03".to_owned())
    );
    when.set_all_day(false);
    assert_eq!(when.start_value(), "2026-12-03T14:30:00");
}

#[test]
fn an_all_day_event_turned_timed_takes_nine_to_ten() {
    let mut when = When::parse("2026-12-03", "2026-12-04", true).unwrap();
    assert_eq!(when.end_value(), "2026-12-04");
    when.set_all_day(false);
    assert_eq!(when.start_value(), "2026-12-03T09:00:00");
    assert_eq!(when.end_value(), "2026-12-04T10:00:00");
}

#[test]
fn a_form_value_that_will_not_parse_is_refused() {
    assert_eq!(When::parse("tomorrow", "2026-12-03", true), None);
}
