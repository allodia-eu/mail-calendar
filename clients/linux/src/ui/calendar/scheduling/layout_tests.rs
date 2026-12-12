use mailcal_bindings::{
    SchedulingChosen,
    SchedulingGroup::{Optional, Organiser, Required, Rooms},
};
use time::{Date, Month};

use super::{
    HEADING_HEIGHT, Item, MAX_DAYS, Metrics, PIXELS_PER_HOUR, ROW_HEIGHT, Shown, arrange,
    clamped_size, dragged_minutes, frame_span, in_frame, moved_start, opening, pinned_label_x,
    reveal, shift_for_first_day, shifted, strip_width, total_height, update_span, x_of,
};

fn day(month: u8, day: u8) -> Date {
    Date::from_calendar_date(2026, Month::try_from(month).unwrap(), day).unwrap()
}

fn chosen(start: (i32, u32), end: (i32, u32)) -> SchedulingChosen {
    SchedulingChosen {
        start_day: start.0,
        start_minutes: start.1,
        end_day: end.0,
        end_minutes: end.1,
    }
}

#[test]
fn groups_are_in_order_and_an_empty_one_keeps_its_heading() {
    let bands = arrange(&[Organiser, Required, Required, Rooms], Metrics::default());
    let items: Vec<Item> = bands.iter().map(|band| band.item).collect();
    assert_eq!(
        items,
        [
            Item::Heading(Organiser),
            Item::Row(0),
            Item::Heading(Required),
            Item::Row(1),
            Item::Row(2),
            Item::Heading(Optional),
            Item::Heading(Rooms),
            Item::Row(3),
        ]
    );
    assert!((bands[1].top - HEADING_HEIGHT).abs() < f64::EPSILON);
    assert!(
        (total_height(&bands) - (4.0 * HEADING_HEIGHT + 4.0 * ROW_HEIGHT)).abs() < f64::EPSILON
    );
}

#[test]
fn without_an_organiser_row_there_is_no_organiser_heading() {
    let bands = arrange(&[], Metrics::default());
    assert_eq!(bands.len(), 3);
    assert_eq!(bands[0].item, Item::Heading(Required));
}

#[test]
fn a_time_lies_along_the_strip_by_day_and_minute() {
    assert!(x_of(0, 0.0, PIXELS_PER_HOUR).abs() < f64::EPSILON);
    assert!((x_of(0, 90.0, PIXELS_PER_HOUR) - 1.5 * PIXELS_PER_HOUR).abs() < 1e-9);
    assert!((x_of(2, 60.0, PIXELS_PER_HOUR) - 49.0 * PIXELS_PER_HOUR).abs() < 1e-9);
    assert!(x_of(-1, 0.0, PIXELS_PER_HOUR) < 0.0);
    assert!((strip_width(3, PIXELS_PER_HOUR) - 72.0 * PIXELS_PER_HOUR).abs() < 1e-9);
}

#[test]
fn the_frame_spans_start_to_end_across_midnight() {
    let (left, right) = frame_span(chosen((0, 23 * 60), (1, 60)), PIXELS_PER_HOUR);
    assert!((right - left - 2.0 * PIXELS_PER_HOUR).abs() < 1e-9);
    assert!(in_frame(left + 1.0, (left, right)));
    assert!(!in_frame(right + 1.0, (left, right)));
}

#[test]
fn a_drag_snaps_to_quarter_hours() {
    let hour = PIXELS_PER_HOUR;
    assert_eq!(dragged_minutes(0.0, hour, false), 0);
    assert_eq!(dragged_minutes(hour * 0.20, hour, false), 15);
    assert_eq!(dragged_minutes(hour * 0.10, hour, false), 0);
    assert_eq!(dragged_minutes(-hour * 0.5, hour, false), -30);
    assert_eq!(dragged_minutes(hour * 1.2, hour, false), 75);
}

#[test]
fn an_all_day_drag_moves_whole_days() {
    let whole = PIXELS_PER_HOUR * 24.0;
    assert_eq!(dragged_minutes(whole * 0.4, PIXELS_PER_HOUR, true), 0);
    assert_eq!(dragged_minutes(whole * 0.6, PIXELS_PER_HOUR, true), 1440);
    assert_eq!(dragged_minutes(-whole * 1.4, PIXELS_PER_HOUR, true), -1440);
}

#[test]
fn a_moved_start_carries_into_the_next_or_previous_day() {
    let at = chosen((1, 23 * 60 + 30), (2, 30));
    assert_eq!(moved_start(at, 30), (2, 0));
    assert_eq!(moved_start(at, -23 * 60 - 30), (1, 0));
    assert_eq!(moved_start(at, -24 * 60), (0, 23 * 60 + 30));
    assert_eq!(
        moved_start(chosen((0, 0), (0, 60)), -15),
        (-1, 24 * 60 - 15)
    );
}

#[test]
fn the_window_opens_on_the_day_before_and_covers_a_week() {
    let shown = Shown::around(day(12, 10));
    assert_eq!(shown.first, day(12, 9));
    assert_eq!(shown.count, 8);
    assert!(shown.covers(day(12, 16)));
    assert!(!shown.covers(day(12, 17)));
    assert!(!shown.covers(day(12, 8)));
}

#[test]
fn the_window_grows_toward_the_side_being_scrolled_to() {
    let shown = Shown::around(day(12, 10));
    assert_eq!(shown.extended(2.0, 5.0), None);
    let later = shown.extended(4.0, 7.5).unwrap();
    assert_eq!((later.first, later.count), (shown.first, 15));
    let earlier = shown.extended(0.5, 4.0).unwrap();
    assert_eq!(earlier.first, day(12, 2));
    assert_eq!(earlier.count, 15);
}

#[test]
fn the_window_never_passes_a_month_and_lets_the_far_side_go() {
    let full = Shown {
        first: day(12, 1),
        count: MAX_DAYS,
    };
    let later = full.extended(25.0, 30.5).unwrap();
    assert_eq!(later.count, MAX_DAYS);
    assert_eq!(later.first, day(12, 8));
    let earlier = full.extended(0.2, 6.0).unwrap();
    assert_eq!(earlier.count, MAX_DAYS);
    assert_eq!(earlier.first, day(11, 24));
}

#[test]
fn the_timeline_opens_at_its_opening_and_moves_only_for_the_end() {
    // A meeting that fits from the opening, an all-day one that does not, and one whose end is
    // beyond the view: the last moves just far enough, never past an hour before its start.
    assert_eq!(opening(800.0, (1600.0, 1675.0), 1000.0, 100.0), 800.0);
    assert_eq!(opening(800.0, (0.0, 2400.0), 1000.0, 100.0), 800.0);
    assert_eq!(opening(800.0, (1900.0, 2000.0), 1000.0, 100.0), 1000.0);
    assert_eq!(opening(800.0, (1900.0, 3500.0), 1000.0, 100.0), 1800.0);
}

#[test]
fn a_frame_out_of_view_is_scrolled_to_with_room_before_it() {
    assert_eq!(reveal((500.0, 600.0), 400.0, 800.0, 100.0), None);
    assert_eq!(reveal((2000.0, 2100.0), 0.0, 800.0, 100.0), Some(1900.0));
    assert_eq!(reveal((50.0, 150.0), 300.0, 800.0, 100.0), Some(0.0));
    assert_eq!(reveal((900.0, 1300.0), 400.0, 800.0, 100.0), Some(800.0));
}

#[test]
fn the_offset_follows_a_first_day_that_moved() {
    let whole = PIXELS_PER_HOUR * 24.0;
    let shift = shift_for_first_day(day(12, 9), day(12, 2), PIXELS_PER_HOUR);
    assert!((shift - 7.0 * whole).abs() < 1e-9);
    let back = shift_for_first_day(day(12, 2), day(12, 9), PIXELS_PER_HOUR);
    assert!((back + 7.0 * whole).abs() < 1e-9);
}

#[test]
fn a_day_name_stays_in_view_while_its_day_is() {
    assert!((pinned_label_x(1000.0, 2000.0, 0.0, 80.0) - 1006.0).abs() < 1e-9);
    assert!((pinned_label_x(1000.0, 2000.0, 1500.0, 80.0) - 1506.0).abs() < 1e-9);
    assert!((pinned_label_x(1000.0, 2000.0, 1990.0, 80.0) - 1914.0).abs() < 1e-9);
}

#[test]
fn an_all_day_span_ends_on_the_day_after_the_last() {
    assert_eq!(
        update_span("2026-12-10", "2026-12-11", true),
        ("2026-12-10".to_owned(), "2026-12-12".to_owned())
    );
    assert_eq!(
        update_span("2026-12-10T10:00:00", "2026-12-10T11:00:00", false),
        (
            "2026-12-10T10:00:00".to_owned(),
            "2026-12-10T11:00:00".to_owned()
        )
    );
}

#[test]
fn a_shifted_frame_keeps_its_length() {
    let moved = shifted(chosen((0, 10 * 60), (0, 11 * 60)), 45);
    assert_eq!(moved, chosen((0, 10 * 60 + 45), (0, 11 * 60 + 45)));
    let across = shifted(chosen((0, 23 * 60), (1, 60)), 60);
    assert_eq!((across.start_day, across.start_minutes), (1, 0));
    assert_eq!((across.end_day, across.end_minutes), (1, 120));
}

#[test]
fn bands_follow_the_measured_heights_and_never_the_smaller() {
    let large = Metrics::measured(70.0, 60.0);
    let bands = arrange(&[Required, Required], large);
    assert!((bands[1].top - 70.0).abs() < f64::EPSILON);
    assert!((total_height(&bands) - (3.0 * 70.0 + 2.0 * 60.0)).abs() < f64::EPSILON);
    assert_eq!(Metrics::measured(10.0, 10.0), Metrics::default());
}

#[test]
fn the_window_never_outgrows_the_monitor() {
    assert_eq!(clamped_size((1100, 720), (1440, 900), 40), (1100, 720));
    assert_eq!(clamped_size((1100, 720), (1024, 768), 40), (984, 720));
    assert_eq!(clamped_size((1100, 720), (800, 600), 40), (760, 560));
}
