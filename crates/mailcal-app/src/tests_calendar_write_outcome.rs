//! What the calendar tells a person after a change that did not succeed: never that it may have
//! been saved when nothing was sent, and never that nothing was saved when it may have been.

use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

use super::{
    CalendarWriteStatus, EventIntent, Intent,
    fakes::{self, CalendarFake, calendar_account, calendar_app, evt},
};

fn kickoff() -> Intent {
    kickoff_at("2026-09-01T09:00:00Z", "2026-09-01T09:30:00Z")
}

fn kickoff_at(start: &str, end: &str) -> Intent {
    Intent::Events(EventIntent::Create {
        title: "Kickoff".to_owned(),
        start: start.to_owned(),
        end: end.to_owned(),
        account: Some("acct-a".to_owned()),
        calendar: None,
        all_day: false,
        timezone: None,
        notes: None,
        location: None,
        recurrence: None,
        invitees: None,
        meeting: None,
    })
}

/// A calendar listed again without its adapter (it no longer connects) still has what was last
/// synced on the grid. A change made there reaches no server, and says so rather than nothing.
#[tokio::test]
async fn a_change_to_a_calendar_that_no_longer_connects_is_not_saved() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(
        vec![calendar_account(
            "acct-a",
            CalendarFake::with_events(vec![fakes::stored_event("standup", "\"v7\"")]),
        )],
        &surfaces,
    );
    app.dispatch(Intent::RefreshCalendar).await;
    let mut disconnected = calendar_account("acct-a", CalendarFake::with_events(Vec::new()));
    disconnected.calendar_provider = None;
    app.add_account_deferred(disconnected).await;

    app.dispatch(kickoff()).await;
    assert_eq!(app.calendar_write_status(), CalendarWriteStatus::NotSaved);

    let edit = app
        .update_event(
            &evt("acct-a", "standup"),
            &mailcal_account::EventEdit {
                title: Some("Standup (kort)".to_owned()),
                ..mailcal_account::EventEdit::default()
            },
        )
        .await;
    assert!(edit.is_err());
    assert_eq!(app.calendar_write_status(), CalendarWriteStatus::NotSaved);
}

/// An edit whose answer was lost after it was sent may have landed, so it is not reported as
/// lost.
#[tokio::test]
async fn an_edit_whose_answer_was_lost_is_unconfirmed() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = calendar_app(
        vec![calendar_account(
            "acct-a",
            CalendarFake::losing_patch_answers(vec![fakes::stored_event("standup", "\"v7\"")]),
        )],
        &surfaces,
    );
    app.dispatch(Intent::RefreshCalendar).await;

    let edit = app
        .update_event(
            &evt("acct-a", "standup"),
            &mailcal_account::EventEdit {
                title: Some("Standup (kort)".to_owned()),
                ..mailcal_account::EventEdit::default()
            },
        )
        .await;
    assert!(edit.is_err());
    assert_eq!(
        app.calendar_write_status(),
        CalendarWriteStatus::Unconfirmed
    );
}

/// A write that lands while a refresh is reading the same calendar is read by that refresh's own
/// pass as it ends, and the grid draws it without a second refresh.
#[tokio::test]
async fn a_write_made_during_a_refresh_is_drawn_when_the_refresh_ends() {
    let today = time::OffsetDateTime::now_utc().date();
    let at = |hour: u8| {
        format!(
            "{:04}-{:02}-{:02}T{hour:02}:00:00Z",
            today.year(),
            u8::from(today.month()),
            today.day()
        )
    };
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = CalendarFake::with_events(Vec::new());
    let fetch = provider.windowed_fetch();
    let app = calendar_app(vec![calendar_account("acct-a", provider)], &surfaces);
    app.dispatch(Intent::RefreshCalendar).await;
    assert_eq!(app.calendar_list().events.len(), 0);

    let (entered, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    fetch.park_next(Arc::clone(&entered), Arc::clone(&release));
    let create = kickoff_at(&at(9), &at(10));
    tokio::join!(app.dispatch(Intent::RefreshCalendar), async {
        entered.notified().await;
        // The refresh holds the calendar, so the write's re-read is busy for as long as the
        // engine tries it, and is left owed.
        app.dispatch(create).await;
        assert_eq!(app.calendar_write_status(), CalendarWriteStatus::Saved);
        assert_eq!(
            app.calendar_list().events.len(),
            0,
            "the store still holds the copy from before the write"
        );
        release.notify_one();
    });

    let drawn = app.calendar_list().events;
    assert_eq!(drawn.len(), 1, "the refresh read what the write owed");
    assert!(
        drawn[0].key.starts_with("/cal/"),
        "the event the write created"
    );
}
