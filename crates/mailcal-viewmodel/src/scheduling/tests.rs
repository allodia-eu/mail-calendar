//! The scheduling projection: unknown is never free, one strength order, one rule for free.
//!
//! Amsterdam is UTC+2 in July, so 10:00 local is 08:00Z. The meeting is Wednesday 8 July
//! 10:00 to 11:00 unless a case says otherwise, and every answer covers the 8th to the 17th.

use engine_api::{BusyKind, BusyPeriod, BusyUnknown, PersonBusy, UtcRange};

use super::*;

fn zone() -> TimeZoneId {
    TimeZoneId::iana("Europe/Amsterdam").expect("valid zone")
}

fn at(raw: &str) -> UtcDateTime {
    raw.parse().expect("valid instant")
}

fn range(start: &str, end: &str) -> UtcRange {
    UtcRange::new(at(start), at(end)).expect("a forward range")
}

fn period(start: &str, end: &str, kind: BusyKind) -> BusyPeriod {
    BusyPeriod::new(range(start, end), kind)
}

/// The days asked: 8 July 00:00 to 17 July 24:00 local.
const ASKED: (&str, &str) = ("2026-07-07T22:00:00Z", "2026-07-17T22:00:00Z");

fn answer(window: (&str, &str), periods: Vec<BusyPeriod>, serial: u64) -> Held {
    Held {
        range: range(ASKED.0, ASKED.1),
        serial,
        busy: PersonBusy::Answered {
            window: range(window.0, window.1),
            periods,
        },
    }
}

/// An answer for the whole of what was asked.
fn whole(periods: Vec<BusyPeriod>) -> Vec<Held> {
    vec![answer(ASKED, periods, 1)]
}

fn unknown(reason: BusyUnknown) -> Vec<Held> {
    vec![Held {
        range: range(ASKED.0, ASKED.1),
        serial: 1,
        busy: PersonBusy::Unknown {
            reason,
            server_status: None,
        },
    }]
}

fn person(address: &str, group: RowGroup, held: Vec<Held>) -> Person {
    Person {
        address: address.to_owned(),
        given_name: None,
        indexed_name: None,
        image_path: None,
        group,
        held,
    }
}

fn wall(day: u8, hour: u8, minute: u8) -> LocalDateTime {
    LocalDateTime::new(2026, 7, day, hour, minute, 0).expect("a real wall clock")
}

fn grid_of(people: &[Person], now: &str) -> SchedulingGrid {
    project(&Input {
        zone: &zone(),
        offer: Offer::Offered,
        chosen: Chosen::Timed {
            start: wall(8, 10, 0),
            end: wall(8, 11, 0),
        },
        first_day: CalendarDate::new(2026, 7, 8).unwrap(),
        day_count: 2,
        now: at(now),
        original: None,
        people,
    })
}

fn grid(people: &[Person]) -> SchedulingGrid {
    grid_of(people, "2026-07-01T00:00:00Z")
}

fn blocks(grid: &SchedulingGrid, address: &str) -> Vec<(u32, u32, u32, BlockKind)> {
    let row = grid.rows.iter().find(|row| row.address == address).unwrap();
    match &row.state {
        RowState::Answered { blocks } => blocks
            .iter()
            .map(|b| (b.day, b.start_minutes, b.end_minutes, b.kind))
            .collect(),
        other => panic!("expected an answered row, got {other:?}"),
    }
}

#[test]
fn a_person_nobody_asked_about_is_loading() {
    let grid = grid(&[person("a@x.test", RowGroup::Required, Vec::new())]);
    assert_eq!(grid.rows[0].state, RowState::Loading);
}

#[test]
fn a_person_the_server_does_not_know_is_unknown_and_draws_nothing() {
    let grid = grid(&[person(
        "a@x.test",
        RowGroup::Required,
        unknown(BusyUnknown::NotFound),
    )]);
    assert_eq!(
        grid.rows[0].state,
        RowState::Unknown {
            reason: UnknownReason::NotFound
        }
    );
}

#[test]
fn every_reason_a_server_gives_is_kept_for_the_client_to_word() {
    for (reason, expected) in [
        (BusyUnknown::NotFound, UnknownReason::NotFound),
        (BusyUnknown::NotPermitted, UnknownReason::NotPermitted),
        (BusyUnknown::RangeTooLarge, UnknownReason::RangeTooLarge),
        (BusyUnknown::NotAnswered, UnknownReason::NotAnswered),
    ] {
        let grid = grid(&[person("a@x.test", RowGroup::Required, unknown(reason))]);
        assert_eq!(grid.rows[0].state, RowState::Unknown { reason: expected });
    }
}

#[test]
fn time_outside_the_window_the_server_answered_for_is_no_information_never_free() {
    // Answered 08:00 to 18:00 local on the 8th only.
    let held = vec![answer(
        ("2026-07-08T06:00:00Z", "2026-07-08T16:00:00Z"),
        vec![period(
            "2026-07-08T07:00:00Z",
            "2026-07-08T08:00:00Z",
            BusyKind::Busy,
        )],
        1,
    )];
    let grid = grid(&[person("a@x.test", RowGroup::Required, held)]);
    assert_eq!(
        blocks(&grid, "a@x.test"),
        vec![
            (0, 0, 480, BlockKind::NoInformation),
            (0, 540, 600, BlockKind::Busy),
            (0, 1080, 1440, BlockKind::NoInformation),
            (1, 0, 1440, BlockKind::NoInformation),
        ]
    );
}

#[test]
fn the_strongest_kind_is_drawn_where_periods_overlap() {
    let held = whole(vec![
        period(
            "2026-07-08T06:00:00Z",
            "2026-07-08T10:00:00Z",
            BusyKind::Tentative,
        ),
        period(
            "2026-07-08T07:00:00Z",
            "2026-07-08T08:00:00Z",
            BusyKind::Busy,
        ),
        period(
            "2026-07-08T07:30:00Z",
            "2026-07-08T11:00:00Z",
            BusyKind::OutOfOffice,
        ),
        period(
            "2026-07-08T09:00:00Z",
            "2026-07-08T12:00:00Z",
            BusyKind::WorkingElsewhere,
        ),
        period(
            "2026-07-08T11:00:00Z",
            "2026-07-08T11:30:00Z",
            BusyKind::Unavailable,
        ),
    ]);
    let grid = grid(&[person("a@x.test", RowGroup::Required, held)]);
    let drawn: Vec<_> = blocks(&grid, "a@x.test")
        .into_iter()
        .filter(|b| b.0 == 0)
        .collect();
    assert_eq!(
        drawn,
        vec![
            (0, 480, 540, BlockKind::Tentative),
            (0, 540, 570, BlockKind::Busy),
            (0, 570, 780, BlockKind::OutOfOffice),
            (0, 780, 810, BlockKind::Unavailable),
            (0, 810, 840, BlockKind::WorkingElsewhere),
        ]
    );
}

#[test]
fn the_order_of_strength_is_out_of_office_busy_unavailable_tentative_working_elsewhere() {
    let mut kinds = [
        BlockKind::WorkingElsewhere,
        BlockKind::Tentative,
        BlockKind::Unavailable,
        BlockKind::Busy,
        BlockKind::OutOfOffice,
    ];
    kinds.sort_by_key(|kind| std::cmp::Reverse(kind.strength()));
    assert_eq!(
        kinds,
        [
            BlockKind::OutOfOffice,
            BlockKind::Busy,
            BlockKind::Unavailable,
            BlockKind::Tentative,
            BlockKind::WorkingElsewhere
        ]
    );
}

#[test]
fn a_kind_the_engine_does_not_name_is_drawn_as_busy() {
    let held = whole(vec![period(
        "2026-07-08T07:00:00Z",
        "2026-07-08T08:00:00Z",
        BusyKind::Other("elsewhere-ish".to_owned()),
    )]);
    let grid = grid(&[person("a@x.test", RowGroup::Required, held)]);
    assert!(blocks(&grid, "a@x.test").contains(&(0, 540, 600, BlockKind::Busy)));
}

#[test]
fn blocks_are_wall_clock_on_the_spring_forward_day() {
    // 29 March 2026: 02:00 never happened, so 09:00 local is 07:00Z (UTC+2 after the change).
    let held = vec![Held {
        range: range("2026-03-28T23:00:00Z", "2026-03-29T22:00:00Z"),
        serial: 1,
        busy: PersonBusy::Answered {
            window: range("2026-03-28T23:00:00Z", "2026-03-29T22:00:00Z"),
            periods: vec![period(
                "2026-03-29T07:00:00Z",
                "2026-03-29T08:00:00Z",
                BusyKind::Busy,
            )],
        },
    }];
    let grid = project(&Input {
        zone: &zone(),
        offer: Offer::Offered,
        chosen: Chosen::Timed {
            start: LocalDateTime::new(2026, 3, 29, 9, 0, 0).unwrap(),
            end: LocalDateTime::new(2026, 3, 29, 10, 0, 0).unwrap(),
        },
        first_day: CalendarDate::new(2026, 3, 29).unwrap(),
        day_count: 1,
        now: at("2026-03-01T00:00:00Z"),
        original: None,
        people: &[person("a@x.test", RowGroup::Required, held)],
    });
    assert_eq!(
        blocks(&grid, "a@x.test"),
        vec![(0, 540, 600, BlockKind::Busy)]
    );
}

#[test]
fn rows_are_grouped_organiser_required_optional_rooms() {
    let held = whole(Vec::new());
    let grid = grid(&[
        person("room@x.test", RowGroup::Rooms, held.clone()),
        person("opt@x.test", RowGroup::Optional, held.clone()),
        person("me@x.test", RowGroup::Organiser, held.clone()),
        person("req@x.test", RowGroup::Required, held),
    ]);
    let order: Vec<_> = grid.rows.iter().map(|row| row.group).collect();
    assert_eq!(
        order,
        [
            RowGroup::Organiser,
            RowGroup::Required,
            RowGroup::Optional,
            RowGroup::Rooms
        ]
    );
}

#[test]
fn the_people_index_names_a_row_before_the_name_it_was_given() {
    let mut named = person("a@x.test", RowGroup::Required, whole(Vec::new()));
    named.given_name = Some("A. Given".to_owned());
    named.indexed_name = Some("Ada Indexed".to_owned());
    let mut given = person("b@x.test", RowGroup::Required, whole(Vec::new()));
    given.given_name = Some("Bea Given".to_owned());
    let bare = person("c@x.test", RowGroup::Required, whole(Vec::new()));
    let grid = grid(&[named, given, bare]);
    let shown: Vec<_> = grid.rows.iter().map(|row| row.name.clone()).collect();
    assert_eq!(
        shown,
        [
            Some("Ada Indexed".to_owned()),
            Some("Bea Given".to_owned()),
            None
        ]
    );
    assert_eq!(grid.rows[0].avatar.initials, "AI");
}

#[test]
fn an_account_that_cannot_ask_shows_no_rows_and_says_why() {
    let grid = project(&Input {
        zone: &zone(),
        offer: Offer::NotOffered(NotOffered::AccountCannot),
        chosen: Chosen::Timed {
            start: wall(8, 10, 0),
            end: wall(8, 11, 0),
        },
        first_day: CalendarDate::new(2026, 7, 8).unwrap(),
        day_count: 2,
        now: at("2026-07-01T00:00:00Z"),
        original: None,
        people: &[person("a@x.test", RowGroup::Required, whole(Vec::new()))],
    });
    assert_eq!(grid.offer, Offer::NotOffered(NotOffered::AccountCannot));
    assert_eq!(grid.rows.len(), 0);
    assert_eq!(grid.everyone_free, None);
    assert_eq!(grid.suggestions.len(), 0);
}

#[test]
fn the_chosen_span_is_a_day_column_and_wall_clock_minutes() {
    let grid = grid(&[]);
    assert_eq!(
        grid.chosen,
        ChosenSpan {
            start_day: 0,
            start_minutes: 600,
            end_day: 0,
            end_minutes: 660
        }
    );
    assert_eq!(grid.days[0].date, "2026-07-08");
    assert_eq!(grid.timezone, "Europe/Amsterdam");
}

#[test]
fn an_all_day_span_covers_whole_columns_and_an_end_on_midnight_belongs_to_the_day_before() {
    let all_day = project(&Input {
        zone: &zone(),
        offer: Offer::Offered,
        chosen: Chosen::AllDay {
            first: CalendarDate::new(2026, 7, 8).unwrap(),
            end: CalendarDate::new(2026, 7, 10).unwrap(),
        },
        first_day: CalendarDate::new(2026, 7, 8).unwrap(),
        day_count: 3,
        now: at("2026-07-01T00:00:00Z"),
        original: None,
        people: &[],
    });
    assert_eq!(
        all_day.chosen,
        ChosenSpan {
            start_day: 0,
            start_minutes: 0,
            end_day: 1,
            end_minutes: 1440
        }
    );
    assert_eq!(all_day.suggestions.len(), 0);
}

#[path = "tests_free.rs"]
mod free;

#[path = "tests_edit.rs"]
mod edit;
