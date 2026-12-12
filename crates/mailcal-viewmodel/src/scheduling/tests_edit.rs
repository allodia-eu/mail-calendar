//! Editing an existing meeting, a clock that goes back, and answers that stop part way.

use super::*;

fn required(address: &str, held: Vec<Held>) -> Person {
    person(address, RowGroup::Required, held)
}

fn input_on<'a>(
    people: &'a [Person],
    zone: &'a TimeZoneId,
    original: Option<(LocalDateTime, LocalDateTime)>,
) -> Input<'a> {
    Input {
        zone,
        offer: Offer::Offered,
        chosen: Chosen::Timed {
            start: wall(8, 10, 0),
            end: wall(8, 11, 0),
        },
        first_day: CalendarDate::new(2026, 7, 8).unwrap(),
        day_count: 2,
        now: at("2026-07-01T00:00:00Z"),
        original,
        people,
    }
}

#[test]
fn a_period_in_the_repeated_hour_is_drawn_not_dropped() {
    // Amsterdam goes back at 01:00Z on 25 October 2026: 03:00 summer time becomes 02:00. The
    // day is 25 hours long, and 02:30 happens twice.
    let day = range("2026-10-24T22:00:00Z", "2026-10-25T23:00:00Z");
    let held = vec![Held {
        range: day,
        serial: 1,
        busy: PersonBusy::Answered {
            window: day,
            periods: vec![period(
                "2026-10-25T00:30:00Z",
                "2026-10-25T01:30:00Z",
                BusyKind::Busy,
            )],
        },
    }];
    let people = [required("a@x.test", held)];
    let zone = zone();
    let grid = project(&Input {
        zone: &zone,
        offer: Offer::Offered,
        chosen: Chosen::Timed {
            start: LocalDateTime::new(2026, 10, 25, 10, 0, 0).unwrap(),
            end: LocalDateTime::new(2026, 10, 25, 11, 0, 0).unwrap(),
        },
        first_day: CalendarDate::new(2026, 10, 25).unwrap(),
        day_count: 1,
        now: at("2026-10-01T00:00:00Z"),
        original: None,
        people: &people,
    });
    assert_eq!(blocks(&grid, "a@x.test"), [(0, 150, 210, BlockKind::Busy)]);
}

#[test]
fn an_answer_that_stops_part_way_blocks_the_time_it_does_not_cover() {
    // Answered to 11:00 local on the 8th and no further: a later time is not known to be free.
    let held = vec![answer(
        ("2026-07-07T22:00:00Z", "2026-07-08T09:00:00Z"),
        Vec::new(),
        1,
    )];
    let grid = grid(&[required("a@x.test", held)]);
    assert_ne!(grid.suggestions.len(), 0);
    assert!(
        grid.suggestions
            .iter()
            .all(|s| s.end.as_str() <= "2026-07-08T11:00:00"),
        "{:?}",
        grid.suggestions
    );
    assert!(grid.suggestions.iter().all(|s| s.not_checked == 0));
}

#[test]
fn suggestions_rank_by_unchecked_then_busy_optional_then_time() {
    // The optional person is answered only to 12:00 and busy 08:00 to 09:00.
    let optional = person(
        "o@x.test",
        RowGroup::Optional,
        vec![answer(
            ("2026-07-07T22:00:00Z", "2026-07-08T10:00:00Z"),
            vec![period(
                "2026-07-08T06:00:00Z",
                "2026-07-08T07:00:00Z",
                BusyKind::Busy,
            )],
            1,
        )],
    );
    let grid = grid(&[required("a@x.test", whole(Vec::new())), optional]);
    let keys: Vec<(u32, u32, String)> = grid
        .suggestions
        .iter()
        .map(|s| (s.not_checked, s.optional_busy, s.start.clone()))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted);
    assert!(keys.iter().any(|key| key.1 == 1) || keys.iter().all(|key| key.0 == 0));
}

fn meeting_itself() -> Vec<BusyPeriod> {
    vec![period(
        "2026-07-08T08:00:00Z",
        "2026-07-08T09:00:00Z",
        BusyKind::Busy,
    )]
}

#[test]
fn the_meeting_being_edited_is_drawn_as_itself_and_is_not_a_clash() {
    let people = [required("a@x.test", whole(meeting_itself()))];
    let zone = zone();
    let original = Some((wall(8, 10, 0), wall(8, 11, 0)));

    let editing = project(&input_on(&people, &zone, original));
    assert_eq!(
        blocks(&editing, "a@x.test"),
        [(0, 600, 660, BlockKind::ThisMeeting)]
    );
    assert_eq!(editing.everyone_free, Some(true));

    let new = project(&input_on(&people, &zone, None));
    assert_eq!(blocks(&new, "a@x.test"), [(0, 600, 660, BlockKind::Busy)]);
    assert_eq!(new.everyone_free, Some(false));
}

#[test]
fn only_a_period_equal_to_the_original_is_the_meeting_itself() {
    let longer = vec![period(
        "2026-07-08T08:00:00Z",
        "2026-07-08T09:30:00Z",
        BusyKind::Busy,
    )];
    let people = [required("a@x.test", whole(longer))];
    let zone = zone();
    let grid = project(&input_on(
        &people,
        &zone,
        Some((wall(8, 10, 0), wall(8, 11, 0))),
    ));
    assert_eq!(blocks(&grid, "a@x.test")[0].3, BlockKind::Busy);
    assert_eq!(grid.everyone_free, Some(false));
}

#[test]
fn the_timeline_opens_on_the_working_day_or_an_hour_before_an_earlier_meeting() {
    let zone = zone();
    let opens = |chosen: Chosen| {
        project(&Input {
            chosen,
            ..input_on(&[], &zone, None)
        })
        .opens_at_minutes
    };
    let timed = |hour, minute| Chosen::Timed {
        start: wall(8, hour, minute),
        end: wall(8, hour + 1, minute),
    };
    assert_eq!(
        opens(timed(16, 0)),
        8 * 60,
        "an afternoon meeting opens at 08:00"
    );
    assert_eq!(opens(timed(9, 0)), 8 * 60, "an hour before 09:00 is 08:00");
    assert_eq!(
        opens(timed(7, 30)),
        6 * 60 + 30,
        "an early meeting keeps an hour before it"
    );
    assert_eq!(
        opens(timed(0, 30)),
        0,
        "never before the day's own midnight"
    );
    let all_day = Chosen::AllDay {
        first: CalendarDate::new(2026, 7, 8).unwrap(),
        end: CalendarDate::new(2026, 7, 9).unwrap(),
    };
    assert_eq!(
        opens(all_day),
        8 * 60,
        "an all-day event opens on the working day"
    );
}
