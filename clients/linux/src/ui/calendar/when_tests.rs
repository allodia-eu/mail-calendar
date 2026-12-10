use time::{Date, Month, PrimitiveDateTime, Time};

use super::When;

fn at(day: u8, hour: u8, minute: u8) -> PrimitiveDateTime {
    PrimitiveDateTime::new(
        Date::from_calendar_date(2026, Month::December, day).unwrap(),
        Time::from_hms(hour, minute, 0).unwrap(),
    )
}

#[test]
fn the_assistant_reads_a_wall_clock_and_an_all_day_events_days() {
    let mut when = When::parse("2026-12-03T14:30:00", "2026-12-03T15:15:00", false).unwrap();
    assert_eq!(when.start_value(), "2026-12-03T14:30:00");
    assert_eq!(when.end_value(), "2026-12-03T15:15:00");
    when.set_all_day(true);
    assert_eq!(
        (when.start_value(), when.end_value()),
        ("2026-12-03".to_owned(), "2026-12-03".to_owned())
    );
}

#[test]
fn a_suggested_time_sets_both_ends() {
    let mut when = When::parse("2026-12-03T14:30:00", "2026-12-03T15:15:00", false).unwrap();
    when.set_span(at(5, 9, 0), at(5, 9, 45));
    assert_eq!(when.start_value(), "2026-12-05T09:00:00");
    assert_eq!(when.end_value(), "2026-12-05T09:45:00");
}

#[test]
fn moving_the_start_moves_the_end_with_it() {
    let mut when = When::parse("2026-12-03T14:30:00", "2026-12-03T15:15:00", false).unwrap();
    when.set_start_at(when.start_day().next_day().unwrap(), 16 * 60);
    assert_eq!(when.start_value(), "2026-12-04T16:00:00");
    assert_eq!(when.end_value(), "2026-12-04T16:45:00");
}

#[test]
fn a_form_value_that_will_not_parse_is_refused() {
    assert_eq!(When::parse("tomorrow", "2026-12-03", true), None);
}
