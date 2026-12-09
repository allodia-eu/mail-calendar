//! Whether everyone is free, and the times suggested.

use super::*;

/// 08:00 to 12:00 local on Wednesday the 8th.
fn busy_morning() -> BusyPeriod {
    period(
        "2026-07-08T06:00:00Z",
        "2026-07-08T10:00:00Z",
        BusyKind::Busy,
    )
}

fn chosen_hour() -> Vec<BusyPeriod> {
    vec![period(
        "2026-07-08T08:00:00Z",
        "2026-07-08T09:00:00Z",
        BusyKind::Busy,
    )]
}

fn free_of(people: &[Person]) -> Option<bool> {
    grid(people).everyone_free
}

fn required(address: &str, held: Vec<Held>) -> Person {
    person(address, RowGroup::Required, held)
}

#[test]
fn everyone_is_free_only_when_everyone_required_was_answered_and_is_free() {
    assert_eq!(
        free_of(&[required("a@x.test", whole(Vec::new()))]),
        Some(true)
    );
}

#[test]
fn one_person_known_to_be_busy_means_not_everyone_is_free_whoever_else_is_unknown() {
    assert_eq!(
        free_of(&[
            required("a@x.test", whole(chosen_hour())),
            required("b@x.test", unknown(BusyUnknown::NotFound)),
        ]),
        Some(false)
    );
}

#[test]
fn an_unknown_person_or_one_still_loading_leaves_it_unsaid() {
    assert_eq!(
        free_of(&[
            required("a@x.test", whole(Vec::new())),
            required("b@x.test", unknown(BusyUnknown::NotPermitted)),
        ]),
        None
    );
    assert_eq!(
        free_of(&[
            required("a@x.test", whole(Vec::new())),
            required("b@x.test", Vec::new()),
        ]),
        None
    );
}

#[test]
fn an_answer_that_does_not_reach_the_meeting_is_not_free() {
    let held = vec![answer(
        ("2026-07-08T09:00:00Z", "2026-07-08T16:00:00Z"),
        Vec::new(),
        1,
    )];
    assert_eq!(free_of(&[required("a@x.test", held)]), None);
}

#[test]
fn optional_people_and_the_organiser_do_not_decide_it() {
    let busy = whole(chosen_hour());
    assert_eq!(
        free_of(&[
            required("a@x.test", whole(Vec::new())),
            person("o@x.test", RowGroup::Optional, busy.clone()),
            person("me@x.test", RowGroup::Organiser, busy),
        ]),
        Some(true)
    );
}

#[test]
fn a_room_is_asked_like_a_required_person() {
    assert_eq!(
        free_of(&[
            required("a@x.test", whole(Vec::new())),
            person("r@x.test", RowGroup::Rooms, whole(chosen_hour())),
        ]),
        Some(false)
    );
}

#[test]
fn nobody_to_ask_says_nothing() {
    assert_eq!(free_of(&[]), None);
    assert_eq!(
        free_of(&[person("o@x.test", RowGroup::Optional, whole(Vec::new()))]),
        None
    );
}

#[test]
fn working_elsewhere_does_not_stop_a_meeting_and_tentative_does() {
    let elsewhere = vec![period(
        "2026-07-08T08:00:00Z",
        "2026-07-08T09:00:00Z",
        BusyKind::WorkingElsewhere,
    )];
    let tentative = vec![period(
        "2026-07-08T08:00:00Z",
        "2026-07-08T09:00:00Z",
        BusyKind::Tentative,
    )];
    assert_eq!(
        free_of(&[required("a@x.test", whole(elsewhere))]),
        Some(true)
    );
    assert_eq!(
        free_of(&[required("a@x.test", whole(tentative))]),
        Some(false)
    );
}

fn slots(grid: &SchedulingGrid) -> Vec<(String, String)> {
    grid.suggestions
        .iter()
        .map(|s| (s.start.clone(), s.end.clone()))
        .collect()
}

#[test]
fn suggestions_are_the_earliest_free_times_that_do_not_overlap() {
    let grid = grid(&[required("a@x.test", whole(vec![busy_morning()]))]);
    let expected: Vec<(String, String)> = (12..=16)
        .map(|hour| {
            (
                format!("2026-07-08T{hour:02}:00:00"),
                format!("2026-07-08T{:02}:00:00", hour + 1),
            )
        })
        .collect();
    assert_eq!(slots(&grid), expected);
    assert_eq!(grid.suggestions[0].day, 0);
    assert_eq!(grid.suggestions[0].start_minutes, 720);
    assert_eq!(grid.suggestions[0].end_minutes, 780);
}

#[test]
fn a_time_starts_on_a_quarter_hour() {
    let busy = period(
        "2026-07-08T06:00:00Z",
        "2026-07-08T10:10:00Z",
        BusyKind::Busy,
    );
    let grid = grid(&[required("a@x.test", whole(vec![busy]))]);
    assert_eq!(grid.suggestions[0].start, "2026-07-08T12:15:00");
}

#[test]
fn fewer_busy_optional_people_rank_before_an_earlier_time() {
    let optional_busy = period(
        "2026-07-08T10:00:00Z",
        "2026-07-08T13:00:00Z",
        BusyKind::Busy,
    );
    let grid = grid(&[
        required("a@x.test", whole(vec![busy_morning()])),
        person("o@x.test", RowGroup::Optional, whole(vec![optional_busy])),
    ]);
    let starts: Vec<_> = grid.suggestions.iter().map(|s| s.start.as_str()).collect();
    assert_eq!(
        starts,
        [
            "2026-07-08T15:00:00",
            "2026-07-08T16:00:00",
            "2026-07-08T17:00:00",
            "2026-07-09T08:00:00",
            "2026-07-09T09:00:00",
        ]
    );
    assert!(grid.suggestions.iter().all(|s| s.optional_busy == 0));
}

#[test]
fn a_time_that_passed_is_not_suggested() {
    // 09:00Z is 11:00 local.
    let grid = grid_of(
        &[required("a@x.test", whole(Vec::new()))],
        "2026-07-08T09:00:00Z",
    );
    assert_eq!(grid.suggestions[0].start, "2026-07-08T11:00:00");
}

#[test]
fn the_chosen_time_is_not_suggested_back() {
    let grid = grid(&[required("a@x.test", whole(Vec::new()))]);
    assert!(
        grid.suggestions
            .iter()
            .all(|s| s.start != "2026-07-08T10:00:00")
    );
}

#[test]
fn weekends_are_skipped_after_the_event_day() {
    // Friday the 10th is busy all day: the next time is Monday the 13th.
    let all_friday = period(
        "2026-07-10T06:00:00Z",
        "2026-07-10T16:00:00Z",
        BusyKind::Busy,
    );
    let grid = project(&Input {
        zone: &zone(),
        offer: Offer::Offered,
        chosen: Chosen::Timed {
            start: wall(10, 10, 0),
            end: wall(10, 11, 0),
        },
        first_day: CalendarDate::new(2026, 7, 10).unwrap(),
        day_count: 1,
        now: at("2026-07-01T00:00:00Z"),
        original: None,
        people: &[required("a@x.test", whole(vec![all_friday]))],
    });
    assert_eq!(grid.suggestions[0].start, "2026-07-13T08:00:00");
    assert_eq!(grid.suggestions[0].day, 3);
}

#[test]
fn somebody_who_could_not_be_checked_blocks_nothing_and_is_counted() {
    let grid = grid(&[
        required("a@x.test", whole(vec![busy_morning()])),
        required("b@x.test", unknown(BusyUnknown::NotFound)),
        person(
            "o@x.test",
            RowGroup::Optional,
            unknown(BusyUnknown::NotAnswered),
        ),
    ]);
    assert_eq!(grid.suggestions.len(), 5);
    assert!(grid.suggestions.iter().all(|s| s.not_checked == 2));
}

#[test]
fn nothing_is_suggested_from_nobody_answered_or_while_anybody_required_is_loading() {
    let none_answered = grid(&[required("a@x.test", unknown(BusyUnknown::NotFound))]);
    assert_eq!(none_answered.suggestions.len(), 0);
    let loading = grid(&[
        required("a@x.test", whole(Vec::new())),
        required("b@x.test", Vec::new()),
    ]);
    assert_eq!(loading.suggestions.len(), 0);
}

#[test]
fn nothing_is_suggested_for_a_meeting_longer_than_the_day_window() {
    let grid = project(&Input {
        zone: &zone(),
        offer: Offer::Offered,
        chosen: Chosen::Timed {
            start: wall(8, 8, 0),
            end: wall(8, 19, 0),
        },
        first_day: CalendarDate::new(2026, 7, 8).unwrap(),
        day_count: 1,
        now: at("2026-07-01T00:00:00Z"),
        original: None,
        people: &[required("a@x.test", whole(Vec::new()))],
    });
    assert_eq!(grid.suggestions.len(), 0);
}

#[test]
fn the_constants_the_contract_states() {
    assert_eq!(SUGGESTION_DAY_START_MINUTE, 480);
    assert_eq!(SUGGESTION_DAY_END_MINUTE, 1080);
    assert_eq!(SUGGESTION_STEP_MINUTES, 15);
    assert_eq!(SUGGESTION_LIMIT, 5);
    assert_eq!(SUGGESTION_DAYS_AHEAD, 7);
}

fn no_time_found(people: &[Person]) -> bool {
    grid(people).no_time_found
}

#[test]
fn no_time_found_only_where_the_search_ran_and_found_nothing() {
    let every_day = (0..30)
        .map(|day| {
            let date = format!("2026-07-{:02}", 8 + day % 20);
            period(
                &format!("{date}T00:00:00Z"),
                &format!("{date}T23:59:00Z"),
                BusyKind::Busy,
            )
        })
        .collect::<Vec<_>>();
    // Answered and busy through the working day of every day searched.
    assert!(no_time_found(&[required("a@x.test", whole(every_day))]));
    // Answered with a slot, still loading, nobody answered, nobody required.
    assert!(!no_time_found(&[required(
        "a@x.test",
        whole(vec![busy_morning()])
    )]));
    assert!(!no_time_found(&[required("a@x.test", Vec::new())]));
    assert!(!no_time_found(&[required(
        "a@x.test",
        unknown(BusyUnknown::NotFound)
    )]));
    assert!(!no_time_found(&[]));
}

#[test]
fn an_all_day_event_never_says_no_time_found() {
    let grid = project(&Input {
        zone: &zone(),
        offer: Offer::Offered,
        chosen: Chosen::AllDay {
            first: CalendarDate::new(2026, 7, 8).unwrap(),
            end: CalendarDate::new(2026, 7, 9).unwrap(),
        },
        first_day: CalendarDate::new(2026, 7, 8).unwrap(),
        day_count: 2,
        now: at("2026-07-01T00:00:00Z"),
        original: None,
        people: &[required("a@x.test", whole(Vec::new()))],
    });
    assert!(!grid.no_time_found);
}
