//! The form's days and the window they write (`docs/automatic-replies.md` rule 7): whole days in
//! the person's zone, a day that is 23 hours long included, and a window set elsewhere to the
//! minute kept until its day is changed.

use engine_api::VacationResponse;
use mailcal_viewmodel::automatic_replies::ReplyRefusal;

use super::{C, I, act, at, change, fixture, form, reply};
use crate::tests_fakes::{FakeVacation, jmap_vacation};

#[tokio::test]
async fn whole_days_start_and_end_at_local_midnight_across_a_clock_change() {
    let held = FakeVacation::new(VacationResponse::default(), jmap_vacation());
    let (app, _) = fixture(&held);
    app.set_timezone("Europe/Amsterdam".to_owned()).await;
    act(&app, I::Opened).await;

    // Summer time starts in Amsterdam on Sunday the 29th of March 2026: that day is 23 hours.
    change(&app, C::SetEnabled { enabled: true }).await;
    change(
        &app,
        C::SetMessage {
            text: "Away.".to_owned(),
        },
    )
    .await;
    change(
        &app,
        C::SetFirstDay {
            date: Some("2026-03-28".to_owned()),
        },
    )
    .await;
    change(
        &app,
        C::SetLastDay {
            date: Some("2026-03-29".to_owned()),
        },
    )
    .await;
    act(&app, I::Save).await;

    let window = held.held().reply.window;
    assert_eq!(
        window.start,
        Some(at(2026, 3, 27, 23, 0)),
        "midnight in winter time"
    );
    assert_eq!(
        window.end,
        Some(at(2026, 3, 29, 22, 0)),
        "the midnight after, in summer time"
    );
    let page = app.automatic_replies_page();
    assert_eq!(form(&page).first_day.date.as_deref(), Some("2026-03-28"));
    assert_eq!(form(&page).last_day.date.as_deref(), Some("2026-03-29"));
    assert_eq!(form(&page).last_day.time, None);
}

#[tokio::test]
async fn a_window_set_elsewhere_to_the_minute_keeps_its_instants_until_its_day_changes() {
    // Set in another app from half past nine on the 1st of July until five on the 10th,
    // Amsterdam time.
    let start = at(2026, 7, 1, 7, 30);
    let end = at(2026, 7, 10, 15, 0);
    let held = FakeVacation::new(reply("Away", "Back soon.", start, end), jmap_vacation());
    let (app, _) = fixture(&held);
    app.set_timezone("Europe/Amsterdam".to_owned()).await;
    act(&app, I::Opened).await;

    let page = app.automatic_replies_page();
    let shown = form(&page);
    assert_eq!(shown.first_day.date.as_deref(), Some("2026-07-01"));
    assert_eq!(shown.first_day.time.as_deref(), Some("09:30"));
    assert_eq!(shown.last_day.date.as_deref(), Some("2026-07-10"));
    assert_eq!(shown.last_day.time.as_deref(), Some("17:00"));

    // The days sent back as shown, as a date picker does, change nothing.
    change(
        &app,
        C::SetFirstDay {
            date: Some("2026-07-01".to_owned()),
        },
    )
    .await;
    change(
        &app,
        C::SetLastDay {
            date: Some("2026-07-10".to_owned()),
        },
    )
    .await;
    change(
        &app,
        C::SetMessage {
            text: "Back on the 13th.".to_owned(),
        },
    )
    .await;
    act(&app, I::Save).await;
    assert_eq!(held.held().reply.window.start, Some(start));
    assert_eq!(held.held().reply.window.end, Some(end));

    // A last day changed is a whole day; the first day keeps its time.
    change(
        &app,
        C::SetLastDay {
            date: Some("2026-07-12".to_owned()),
        },
    )
    .await;
    act(&app, I::Save).await;
    assert_eq!(held.held().reply.window.start, Some(start));
    assert_eq!(held.held().reply.window.end, Some(at(2026, 7, 12, 22, 0)));
    let page = app.automatic_replies_page();
    assert_eq!(form(&page).first_day.time.as_deref(), Some("09:30"));
    assert_eq!(form(&page).last_day.time, None);
}

#[tokio::test]
async fn a_last_day_left_empty_runs_the_reply_on() {
    let held = FakeVacation::new(
        reply(
            "Away",
            "Back soon.",
            at(2026, 7, 1, 0, 0),
            at(2026, 7, 3, 0, 0),
        ),
        jmap_vacation(),
    );
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    change(&app, C::SetLastDay { date: None }).await;
    act(&app, I::Save).await;

    assert_eq!(held.held().reply.window.end, None);
    assert_eq!(form(&app.automatic_replies_page()).last_day.date, None);
}

#[tokio::test]
async fn a_last_day_before_the_first_day_holds_save() {
    let held = FakeVacation::new(
        reply(
            "Away",
            "Back soon.",
            at(2026, 7, 1, 0, 0),
            at(2026, 7, 3, 0, 0),
        ),
        jmap_vacation(),
    );
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    change(
        &app,
        C::SetLastDay {
            date: Some("2026-06-30".to_owned()),
        },
    )
    .await;

    let page = app.automatic_replies_page();
    assert_eq!(form(&page).refusal, Some(ReplyRefusal::EndsBeforeStart));
    assert!(!form(&page).can_save);
    act(&app, I::Save).await;
    assert_eq!(held.held().writes.len(), 0);

    // One day long is a window: the first day is the last.
    change(
        &app,
        C::SetLastDay {
            date: Some("2026-07-01".to_owned()),
        },
    )
    .await;
    assert_eq!(form(&app.automatic_replies_page()).refusal, None);
}

#[tokio::test]
async fn a_day_that_is_not_one_changes_nothing() {
    let held = FakeVacation::new(
        reply(
            "Away",
            "Back soon.",
            at(2026, 7, 1, 0, 0),
            at(2026, 7, 3, 0, 0),
        ),
        jmap_vacation(),
    );
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    for date in ["2026-02-30", "1 July", "2026-7-1"] {
        change(
            &app,
            C::SetFirstDay {
                date: Some(date.to_owned()),
            },
        )
        .await;
    }

    assert!(!form(&app.automatic_replies_page()).changed);
}

#[tokio::test]
async fn a_day_that_starts_at_one_where_the_clock_changes_at_midnight_shows_no_time() {
    // Chile's summer time starts at midnight on Sunday the 6th of September 2026: that day starts
    // at one o'clock.
    let held = FakeVacation::new(VacationResponse::default(), jmap_vacation());
    let (app, _) = fixture(&held);
    app.set_timezone("America/Santiago".to_owned()).await;
    act(&app, I::Opened).await;

    change(&app, C::SetEnabled { enabled: true }).await;
    change(
        &app,
        C::SetMessage {
            text: "Away.".to_owned(),
        },
    )
    .await;
    change(
        &app,
        C::SetFirstDay {
            date: Some("2026-09-06".to_owned()),
        },
    )
    .await;
    change(
        &app,
        C::SetLastDay {
            date: Some("2026-09-06".to_owned()),
        },
    )
    .await;
    act(&app, I::Save).await;

    assert_eq!(held.held().reply.window.start, Some(at(2026, 9, 6, 4, 0)));
    let page = app.automatic_replies_page();
    assert_eq!(form(&page).first_day.date.as_deref(), Some("2026-09-06"));
    assert_eq!(form(&page).first_day.time, None, "a whole day");
}
