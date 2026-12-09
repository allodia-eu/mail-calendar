//! The scheduling assistant through the core: what a client tells it, what it asks of the
//! server, and what it draws from the answer. A client reads these cases as the contract:
//! unknown is never free, a burst of changes asks once, a late answer never lands.

use std::{
    sync::{Arc, Mutex, atomic::Ordering},
    time::Duration,
};

use engine_api::{BusyKind, BusyUnknown, ProviderError, RoomCoverage, UtcRange};
use mailcal_viewmodel::scheduling::{
    BlockKind, NotOffered, Offer, RowGroup, RowState, SchedulingGrid, UnknownReason,
};

use super::{
    DEBOUNCE, RoomsCoverage, RoomsState, SchedulingIntent, SchedulingKind, SchedulingPerson,
    SchedulingRole, SchedulingSpan,
};
use crate::{
    App, Intent, Surface,
    tests_fakes::{CalendarFake, FreeBusyFake, Says, calendar_account, calendar_app},
};

#[path = "tests_logging.rs"]
mod logging;
#[path = "tests_names.rs"]
mod names;
#[path = "tests_retry.rs"]
mod retry;

/// Far enough ahead that no time in these cases has passed.
const DAY: &str = "2030-07-08";

struct Rig {
    app: App<CalendarFake>,
    fake: Arc<FreeBusyFake>,
    surfaces: Arc<Mutex<Vec<Surface>>>,
    clock: Arc<Mutex<Duration>>,
}

impl App<CalendarFake> {
    fn set_scheduling_clock(&self, now: impl Fn() -> Duration + Send + Sync + 'static) {
        self.scheduling_state().clock = super::Clock(Arc::new(now));
    }
}

/// An app whose one account, `work`, asks `fake` for busy times, its calendar listed.
async fn rig() -> Rig {
    let fake = FreeBusyFake::new();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let account = calendar_account(
        "work",
        CalendarFake::with_events(Vec::new()).with_free_busy(Arc::clone(&fake)),
    );
    let app = calendar_app(vec![account], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    let clock = Arc::new(Mutex::new(Duration::ZERO));
    let read = Arc::clone(&clock);
    app.set_scheduling_clock(move || *read.lock().unwrap());
    Rig {
        app,
        fake,
        surfaces,
        clock,
    }
}

fn open(app: &App<CalendarFake>) {
    app.scheduling_intent(SchedulingIntent::Open {
        account: "work".to_owned(),
        calendar: "cal".to_owned(),
        zone: "Europe/Amsterdam".to_owned(),
        original: None,
    });
}

fn person(address: &str, role: SchedulingRole, kind: SchedulingKind) -> SchedulingPerson {
    SchedulingPerson {
        address: address.to_owned(),
        name: None,
        role,
        kind,
    }
}

fn required(address: &str) -> SchedulingPerson {
    person(address, SchedulingRole::Required, SchedulingKind::Person)
}

/// The meeting, 10:00 to 11:00 on [`DAY`].
fn update(app: &App<CalendarFake>, people: Vec<SchedulingPerson>) -> bool {
    app.scheduling_intent(SchedulingIntent::Update {
        span: SchedulingSpan {
            start: format!("{DAY}T10:00:00"),
            end: format!("{DAY}T11:00:00"),
            all_day: false,
        },
        people,
    })
}

/// Opens, updates with `people` and runs what was asked (no timer, so at once).
async fn asked(rig: &Rig, people: Vec<SchedulingPerson>) -> SchedulingGrid {
    open(&rig.app);
    assert!(
        update(&rig.app, people),
        "nothing debounces without a timer"
    );
    rig.app.run_scheduling().await;
    rig.app.scheduling_grid().expect("a grid")
}

fn row<'a>(grid: &'a SchedulingGrid, address: &str) -> &'a mailcal_viewmodel::scheduling::Row {
    grid.rows
        .iter()
        .find(|row| row.address == address)
        .unwrap_or_else(|| panic!("no row for {address}"))
}

fn range(start: &str, end: &str) -> UtcRange {
    UtcRange::new(start.parse().unwrap(), end.parse().unwrap()).unwrap()
}

#[tokio::test]
async fn a_calendar_row_says_whether_its_account_can_be_asked_and_lists_rooms() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(
        vec![
            calendar_account(
                "asks",
                CalendarFake::with_events(Vec::new()).with_free_busy(FreeBusyFake::new()),
            ),
            calendar_account("silent", CalendarFake::with_events(Vec::new())),
        ],
        &surfaces,
    );
    app.dispatch(Intent::RefreshCalendar).await;
    let page = app.calendar_range(
        app.week_start_date(engine_api::CalendarDate::new(2030, 7, 8).unwrap()),
        7,
    );
    let flags = |account: &str| {
        let row = page
            .calendars
            .iter()
            .find(|r| r.account == account)
            .unwrap();
        (row.can_check_availability, row.can_list_rooms)
    };
    assert_eq!(flags("asks"), (true, true));
    assert_eq!(flags("silent"), (false, false));
}

#[tokio::test]
async fn the_account_is_asked_once_for_everybody_and_the_organiser_over_the_week_ahead() {
    let rig = rig().await;
    let grid = asked(&rig, vec![required("ada@x.test"), required("bob@x.test")]).await;

    assert_eq!(rig.fake.ask_count(), 1);
    let ask = rig.fake.asks.lock().unwrap()[0].clone();
    assert_eq!(ask.addresses, ["me@work.local", "ada@x.test", "bob@x.test"]);
    // The event's day through seven days after, whole days in the editor's zone.
    assert_eq!(
        ask.range,
        range("2030-07-07T22:00:00Z", "2030-07-15T22:00:00Z")
    );
    let groups: Vec<_> = grid.rows.iter().map(|row| row.group).collect();
    assert_eq!(
        groups,
        [RowGroup::Organiser, RowGroup::Required, RowGroup::Required]
    );
}

#[tokio::test]
async fn what_the_server_says_is_drawn_and_what_it_does_not_is_unknown_never_free() {
    let rig = rig().await;
    rig.fake.say(
        "ada@x.test",
        Says::Busy(vec![(
            format!("{DAY}T08:00:00Z"),
            format!("{DAY}T09:00:00Z"),
            BusyKind::Busy,
        )]),
    );
    rig.fake
        .say("bob@x.test", Says::Unknown(BusyUnknown::NotFound));
    rig.fake.say("carl@x.test", Says::Left);
    rig.fake.say(
        "dina@x.test",
        Says::OnlyWindow(format!("{DAY}T12:00:00Z"), format!("{DAY}T13:00:00Z")),
    );
    let people = ["ada", "bob", "carl", "dina"]
        .map(|name| required(&format!("{name}@x.test")))
        .to_vec();
    let grid = asked(&rig, people).await;

    let RowState::Answered { blocks } = &row(&grid, "ada@x.test").state else {
        panic!("ada was answered");
    };
    assert!(
        blocks
            .iter()
            .any(|b| (b.day, b.start_minutes, b.end_minutes, b.kind)
                == (0, 600, 660, BlockKind::Busy))
    );
    assert_eq!(
        row(&grid, "bob@x.test").state,
        RowState::Unknown {
            reason: UnknownReason::NotFound
        }
    );
    assert_eq!(
        row(&grid, "carl@x.test").state,
        RowState::Unknown {
            reason: UnknownReason::NotAnswered
        },
        "an address the server left out of its answer is unknown, never free"
    );
    let RowState::Answered { blocks } = &row(&grid, "dina@x.test").state else {
        panic!("dina was answered for a window");
    };
    assert_eq!(blocks[0].kind, BlockKind::NoInformation);
    assert_eq!(grid.everyone_free, Some(false), "ada is known to be busy");
}

#[tokio::test]
async fn changes_in_a_burst_ask_once_for_where_they_came_to_rest() {
    let rig = rig().await;
    let timers: Arc<Mutex<Vec<(Duration, u64)>>> = Arc::default();
    let seen = Arc::clone(&timers);
    rig.app.set_scheduling_timer(move |after, generation| {
        seen.lock().unwrap().push((after, generation));
    });
    open(&rig.app);
    for people in [
        vec![required("a@x.test")],
        vec![required("a@x.test"), required("b@x.test")],
        vec![
            required("a@x.test"),
            required("b@x.test"),
            required("c@x.test"),
        ],
    ] {
        assert!(!update(&rig.app, people), "a change waits for its timer");
    }
    let timers = timers.lock().unwrap().clone();
    assert_eq!(timers.len(), 3);
    assert!(timers.iter().all(|(after, _)| *after == DEBOUNCE));

    // The first two timers are late: only the last one asked for acts.
    rig.app.scheduling_timer_fired(timers[0].1);
    rig.app.scheduling_timer_fired(timers[1].1);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 0);

    rig.app.scheduling_timer_fired(timers[2].1);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 1);
    let asked = rig.fake.asks.lock().unwrap()[0].addresses.clone();
    assert_eq!(asked, ["me@work.local", "a@x.test", "b@x.test", "c@x.test"]);
}

#[tokio::test]
async fn the_runner_starts_the_ask_when_the_debounce_ends() {
    let rig = rig().await;
    let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = Arc::clone(&started);
    rig.app.set_scheduling_runner(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    rig.app.set_scheduling_timer(|_, _| {});
    open(&rig.app);
    update(&rig.app, vec![required("a@x.test")]);
    let generation = rig.app.scheduling_state().debounce;
    rig.app.scheduling_timer_fired(generation);
    assert_eq!(started.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn scrolling_to_days_already_held_asks_nothing_and_to_new_days_asks_only_for_them() {
    let rig = rig().await;
    asked(&rig, vec![required("ada@x.test")]).await;
    assert_eq!(rig.fake.ask_count(), 1);

    // Days the week's answer holds.
    rig.app.scheduling_intent(SchedulingIntent::ShowDays {
        first: "2030-07-09".to_owned(),
        count: 3,
    });
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 1);

    // Two days beyond it.
    rig.app.scheduling_intent(SchedulingIntent::ShowDays {
        first: "2030-07-20".to_owned(),
        count: 2,
    });
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 2);
    let ask = rig.fake.asks.lock().unwrap()[1].clone();
    assert_eq!(
        ask.range,
        range("2030-07-19T22:00:00Z", "2030-07-21T22:00:00Z")
    );
    assert_eq!(ask.addresses, ["me@work.local", "ada@x.test"]);
}

#[tokio::test]
async fn an_answer_is_asked_for_again_when_it_is_five_minutes_old() {
    let rig = rig().await;
    asked(&rig, vec![required("ada@x.test")]).await;

    *rig.clock.lock().unwrap() = Duration::from_secs(299);
    update(&rig.app, vec![required("ada@x.test")]);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 1, "still fresh");

    *rig.clock.lock().unwrap() = Duration::from_secs(301);
    update(&rig.app, vec![required("ada@x.test")]);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 2);
}

#[tokio::test]
async fn reopening_the_editor_asks_again() {
    let rig = rig().await;
    asked(&rig, vec![required("ada@x.test")]).await;
    rig.app.scheduling_intent(SchedulingIntent::Close);
    assert!(
        rig.app.scheduling_grid().is_none(),
        "closing drops everything"
    );
    asked(&rig, vec![required("ada@x.test")]).await;
    assert_eq!(rig.fake.ask_count(), 2);
}

#[tokio::test]
async fn an_answer_that_arrives_after_the_editor_closed_never_lands_in_the_next_one() {
    let rig = rig().await;
    rig.fake.held_back.store(true, Ordering::SeqCst);
    rig.fake.say(
        "ada@x.test",
        Says::Busy(vec![(
            format!("{DAY}T08:00:00Z"),
            format!("{DAY}T09:00:00Z"),
            BusyKind::Busy,
        )]),
    );
    // The second editor's changes wait for their debounce, so only the first one asks.
    rig.app.set_scheduling_timer(|_, _| {});
    open(&rig.app);
    update(&rig.app, vec![required("ada@x.test")]);
    let generation = rig.app.scheduling_state().debounce;
    rig.app.scheduling_timer_fired(generation);
    let run = rig.app.run_scheduling();
    let driver = async {
        rig.fake.arrived().await;
        rig.app.scheduling_intent(SchedulingIntent::Close);
        open(&rig.app);
        update(&rig.app, vec![required("ada@x.test")]);
        rig.fake.release();
    };
    tokio::join!(run, driver);

    let grid = rig.app.scheduling_grid().expect("the second editor's grid");
    assert_eq!(
        row(&grid, "ada@x.test").state,
        RowState::Loading,
        "the first editor's answer was dropped"
    );
}

#[tokio::test]
async fn a_row_is_loading_until_it_is_answered() {
    let rig = rig().await;
    open(&rig.app);
    let timers = Arc::new(Mutex::new(0));
    let count = Arc::clone(&timers);
    rig.app
        .set_scheduling_timer(move |_, _| *count.lock().unwrap() += 1);
    update(&rig.app, vec![required("ada@x.test")]);
    let grid = rig.app.scheduling_grid().unwrap();
    assert_eq!(row(&grid, "ada@x.test").state, RowState::Loading);
    assert!(
        rig.surfaces.lock().unwrap().contains(&Surface::Scheduling),
        "the client is told to pull"
    );
}

#[tokio::test]
async fn an_account_found_unable_to_answer_is_not_offered_and_is_not_asked_again() {
    let rig = rig().await;
    *rig.fake.failure.lock().unwrap() = Some(|| ProviderError::invalid_state("personal account"));
    let grid = asked(&rig, vec![required("ada@x.test")]).await;
    assert_eq!(grid.offer, Offer::NotOffered(NotOffered::AccountCannot));
    assert_eq!(grid.rows.len(), 0);

    assert!(!update(&rig.app, vec![required("ada@x.test")]));
    assert_eq!(rig.fake.ask_count(), 1);
}

#[tokio::test]
async fn a_server_that_cannot_be_asked_is_not_offered_and_nothing_is_asked() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(
        vec![calendar_account(
            "work",
            CalendarFake::with_events(Vec::new()),
        )],
        &surfaces,
    );
    app.dispatch(Intent::RefreshCalendar).await;
    open(&app);
    assert!(!update(&app, vec![required("ada@x.test")]));
    let grid = app.scheduling_grid().unwrap();
    assert_eq!(grid.offer, Offer::NotOffered(NotOffered::ServerCannot));
}

#[tokio::test]
async fn a_failed_ask_leaves_everybody_unknown_and_is_tried_again_a_little_later() {
    let rig = rig().await;
    *rig.fake.failure.lock().unwrap() = Some(|| ProviderError::retryable("offline"));
    let grid = asked(&rig, vec![required("ada@x.test")]).await;
    assert_eq!(grid.offer, Offer::Offered);
    assert_eq!(
        row(&grid, "ada@x.test").state,
        RowState::Unknown {
            reason: UnknownReason::NotAnswered
        }
    );

    *rig.fake.failure.lock().unwrap() = None;
    update(&rig.app, vec![required("ada@x.test")]);
    rig.app.run_scheduling().await;
    assert_eq!(rig.fake.ask_count(), 1, "not at once");

    *rig.clock.lock().unwrap() = Duration::from_secs(16);
    update(&rig.app, vec![required("ada@x.test")]);
    rig.app.run_scheduling().await;
    let grid = rig.app.scheduling_grid().unwrap();
    assert!(matches!(
        row(&grid, "ada@x.test").state,
        RowState::Answered { .. }
    ));
}

#[tokio::test]
async fn a_server_that_lists_no_rooms_says_so_and_the_list_is_empty() {
    let rig = rig().await;
    rig.fake.list(&[], RoomCoverage::NotListed);
    open(&rig.app);
    rig.app.scheduling_intent(SchedulingIntent::ListRooms);
    rig.app.run_scheduling().await;
    let rooms = rig.app.scheduling_rooms();
    assert_eq!(rooms.coverage, RoomsCoverage::NotListed);
    assert_eq!(rooms.rooms.len(), 0);
}

#[tokio::test]
async fn rooms_are_asked_like_people_and_listed_once_per_session() {
    let rig = rig().await;
    rig.fake.list(
        &[("room1@x.test", "Boardroom"), ("room2@x.test", "Den")],
        RoomCoverage::VisibleOnly,
    );
    open(&rig.app);
    assert_eq!(rig.app.scheduling_rooms().state, RoomsState::NotAsked);
    assert!(rig.app.scheduling_intent(SchedulingIntent::ListRooms));
    rig.app.run_scheduling().await;

    let rooms = rig.app.scheduling_rooms();
    assert_eq!(rooms.state, RoomsState::Listed);
    assert_eq!(rooms.coverage, RoomsCoverage::VisibleOnly);
    assert_eq!(rooms.rooms[0].address, "room1@x.test");
    assert_eq!(rooms.rooms[0].name.as_deref(), Some("Boardroom"));

    assert!(!rig.app.scheduling_intent(SchedulingIntent::ListRooms));
    assert_eq!(rig.fake.room_reads.load(Ordering::SeqCst), 1);

    update(
        &rig.app,
        vec![person(
            "room1@x.test",
            SchedulingRole::Required,
            SchedulingKind::Room,
        )],
    );
    rig.app.run_scheduling().await;
    let grid = rig.app.scheduling_grid().unwrap();
    assert_eq!(row(&grid, "room1@x.test").group, RowGroup::Rooms);
}

#[tokio::test]
async fn the_name_an_editor_gave_is_kept_where_the_people_index_knows_none() {
    let rig = rig().await;
    let mut ada = required("ada@x.test");
    ada.name = Some("Ada L.".to_owned());
    let grid = asked(&rig, vec![ada]).await;
    assert_eq!(row(&grid, "ada@x.test").name.as_deref(), Some("Ada L."));
}
