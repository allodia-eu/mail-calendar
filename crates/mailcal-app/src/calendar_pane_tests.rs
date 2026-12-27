//! The calendar pane through the app: the grouping in the account order, a shut group that
//! survives a relaunch, and where a mini-month press seats the grid.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_api::CalendarDate;
use mailcal_account::CalendarLayout;
use mailcal_rules::calendar::pane::{CalendarPane, MiniDay, ShownSpan};

use super::{CalendarPaneQuery, CalendarSeat};
use crate::{
    Intent, Surface,
    preferences_file::ScratchPreferences,
    tests_fakes::{CalendarFake, calendar_account, calendar_app, calendar_app_with_prefs},
};

fn date(raw: &str) -> CalendarDate {
    raw.parse().expect("a valid date")
}

/// Two accounts whose ids sort the other way round from the order they were added in.
fn accounts() -> Vec<crate::Account<CalendarFake>> {
    vec![
        calendar_account(
            "zulu",
            CalendarFake::on_dav(&[("home", "h-1"), ("family", "f-1")], Vec::new()),
        ),
        calendar_account(
            "alpha",
            CalendarFake::on_dav(&[("work", "w-1")], Vec::new()),
        ),
    ]
}

#[tokio::test]
async fn groups_follow_the_account_order_and_a_shut_group_signals_the_calendar() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(accounts(), &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;

    let groups = app.calendar_groups();
    let accounts: Vec<&str> = groups.iter().map(|group| group.account.as_str()).collect();
    assert_eq!(accounts, ["zulu", "alpha"]);
    assert_eq!(groups[0].address, "me@zulu.local");
    assert_eq!(groups[0].calendars.len(), 2);
    assert!(groups.iter().all(|group| group.expanded));

    surfaces.lock().unwrap().clear();
    app.set_calendar_group_expanded("zulu", false);
    assert_eq!(surfaces.lock().unwrap().as_slice(), [Surface::Calendar]);
    assert!(!app.calendar_groups()[0].expanded);

    // Saying it again changes nothing, so it signals nothing.
    surfaces.lock().unwrap().clear();
    app.set_calendar_group_expanded("zulu", false);
    assert!(surfaces.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_shut_group_survives_a_relaunch() {
    let scratch = ScratchPreferences::new();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let first = calendar_app_with_prefs(accounts(), scratch.path(), &surfaces);
    first.set_calendar_group_expanded("alpha", false);
    assert!(first.settle_preferences_within(Duration::from_secs(5)));
    drop(first);

    let second = calendar_app_with_prefs(accounts(), scratch.path(), &surfaces);
    second.dispatch(Intent::RefreshCalendar).await;
    let groups = second.calendar_groups();
    assert!(groups[0].expanded, "zulu was never shut");
    assert!(!groups[1].expanded, "alpha stays shut after the relaunch");
}

#[tokio::test]
async fn the_pane_reads_the_layout_it_is_given() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(accounts(), &surfaces);
    let query = CalendarPaneQuery {
        today: "2026-11-18".to_owned(),
        layout: CalendarLayout::Week,
        anchor: "2026-11-16".to_owned(),
        columns: 7,
        month: None,
    };

    let week = app.calendar_pane(&query, date("2026-11-18"));
    assert_eq!(week.month.first, "2026-11-01");
    let shown = week
        .month
        .weeks
        .iter()
        .flat_map(|row| &row.days)
        .filter(|day| day.shown != ShownSpan::Outside)
        .count();
    assert_eq!(shown, 7);

    // The month layout follows its anchor and marks no days.
    let month = app.calendar_pane(
        &CalendarPaneQuery {
            layout: CalendarLayout::Month,
            anchor: "2027-02-10".to_owned(),
            ..query
        },
        date("2026-11-18"),
    );
    assert_eq!(month.month.first, "2027-02-01");
    assert!(
        month
            .month
            .weeks
            .iter()
            .flat_map(|row| &row.days)
            .all(|day| day.shown == ShownSpan::Outside)
    );
}

#[tokio::test]
async fn a_date_that_cannot_be_read_falls_back_and_never_fails_the_draw() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(accounts(), &surfaces);
    let clock = date("2026-11-18");
    let query = |today: &str, anchor: &str, month: Option<&str>| CalendarPaneQuery {
        today: today.to_owned(),
        layout: CalendarLayout::Week,
        anchor: anchor.to_owned(),
        columns: 7,
        month: month.map(str::to_owned),
    };
    let day = |pane: &CalendarPane, wanted: fn(&MiniDay) -> bool| {
        let mut days = pane.month.weeks.iter().flat_map(|week| &week.days);
        days.find(|day| wanted(day)).map(|day| day.date.clone())
    };

    // A bad `today` is the clock's day; a good anchor stays.
    let pane = app.calendar_pane(&query("", "2026-11-09", None), clock);
    assert_eq!(
        day(&pane, |day| day.is_today).as_deref(),
        Some("2026-11-18")
    );
    let first_shown = day(&pane, |day| day.shown != ShownSpan::Outside);
    assert_eq!(first_shown.as_deref(), Some("2026-11-09"));

    // A bad `anchor` is the query's today, not the clock's.
    let pane = app.calendar_pane(&query("2027-02-10", "2027-02-30", None), clock);
    assert_eq!(pane.month.first, "2027-02-01");
    let first_shown = day(&pane, |day| day.shown != ShownSpan::Outside);
    assert_eq!(first_shown.as_deref(), Some("2027-02-10"));

    // A bad `month` follows the grid; a good one pages.
    let pane = app.calendar_pane(&query("2026-11-18", "2026-11-16", Some("soon")), clock);
    assert_eq!(pane.month.first, "2026-11-01");
    let pane = app.calendar_pane(
        &query("2026-11-18", "2026-11-16", Some("2027-01-01")),
        clock,
    );
    assert_eq!(pane.month.first, "2027-01-01");
}

#[tokio::test]
async fn a_pressed_day_seats_each_layout() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(accounts(), &surfaces);
    // Wednesday 18 November 2026; the default week starts on Monday.
    let day = date("2026-11-18");
    let seat = |layout| app.calendar_seat(day, layout);

    for layout in [CalendarLayout::Week, CalendarLayout::WorkWeek] {
        assert_eq!(
            seat(layout),
            CalendarSeat {
                layout,
                anchor: "2026-11-16".to_owned(),
            }
        );
    }
    for layout in [
        CalendarLayout::Day,
        CalendarLayout::ThreeDay,
        CalendarLayout::Month,
    ] {
        assert_eq!(
            seat(layout),
            CalendarSeat {
                layout,
                anchor: day.to_string(),
            }
        );
    }
    assert_eq!(
        seat(CalendarLayout::Agenda),
        CalendarSeat {
            layout: CalendarLayout::Day,
            anchor: day.to_string(),
        }
    );
}

#[tokio::test]
async fn a_hidden_calendar_leaves_the_agenda_as_it_leaves_the_grid() {
    use engine_core::{ids::CalendarId, membership::Memberships};

    let on = |calendar: &str, key: &str| {
        let mut event = crate::tests_fakes::event_from_today(key, 1, 9, 30);
        event.calendars = Memberships::of_one(CalendarId::try_from(calendar).unwrap());
        event
    };
    let provider = CalendarFake::on_dav(
        &[("home", "h-1"), ("work", "w-1")],
        vec![on("home", "evt-home"), on("work", "evt-work")],
    );
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(vec![calendar_account("acct", provider)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    let keys = |app: &crate::App<CalendarFake>| {
        let mut keys: Vec<String> = app
            .calendar_list()
            .events
            .into_iter()
            .map(|row| row.key)
            .collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&app), ["evt-home", "evt-work"]);

    app.set_calendar_visible("acct", "work", false).await;
    assert_eq!(
        keys(&app),
        ["evt-home"],
        "the hidden calendar's event stayed in the agenda"
    );

    app.set_calendar_visible("acct", "work", true).await;
    assert_eq!(keys(&app), ["evt-home", "evt-work"]);
}

/// The focus date through the app (`docs/calendar.md`, "The focus date"): stepped by the layout's
/// own period, carried across a view switch, and rung on the month and the mini month.
#[tokio::test]
async fn the_focus_moves_by_the_layouts_period_and_is_rung_where_it_is() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(accounts(), &surfaces);
    let today = date("2026-11-19");
    assert_eq!(app.calendar_focus(today), today, "the focus opens on today");

    app.set_calendar_focus(date("2027-09-13"));
    assert_eq!(
        app.step_calendar_focus(CalendarLayout::Month, 1, today),
        date("2027-10-13"),
        "a month on keeps the day of the month"
    );
    assert_eq!(
        app.step_calendar_focus(CalendarLayout::Week, 1, today),
        date("2027-10-20")
    );
    assert_eq!(
        app.step_calendar_focus(CalendarLayout::Agenda, 1, today),
        date("2027-10-20"),
        "the agenda shows no period, so it leaves the focus"
    );
    // The week drawn from it is the week holding it, whatever view was open before.
    assert_eq!(
        app.calendar_seat(app.calendar_focus(today), CalendarLayout::Week)
            .anchor,
        "2027-10-18"
    );
    assert_eq!(
        app.step_calendar_focus(CalendarLayout::Month, -11, today),
        today,
        "a step into the month that holds today lands on today"
    );

    app.set_calendar_focus(date("2026-11-24"));
    let month = app.month_page(date("2026-11-01"));
    let rung: Vec<&str> = month
        .grid
        .cells
        .iter()
        .filter(|cell| cell.is_focus)
        .map(|cell| cell.date.as_str())
        .collect();
    assert_eq!(rung, ["2026-11-24"]);
    let pane = app.calendar_pane(
        &CalendarPaneQuery {
            today: today.to_string(),
            layout: CalendarLayout::Month,
            anchor: "2026-11-24".to_owned(),
            columns: 7,
            month: None,
        },
        today,
    );
    let rung: Vec<&str> = pane
        .month
        .weeks
        .iter()
        .flat_map(|week| &week.days)
        .filter(|day| day.is_focus)
        .map(|day| day.date.as_str())
        .collect();
    assert_eq!(rung, ["2026-11-24"]);
}
