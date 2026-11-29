//! The form's window and the instants it writes (`docs/automatic-replies.md` rule 7): a day and a
//! time on the person's wall clock, a time the clock skips or shows twice placed one way, and a
//! window read from elsewhere kept to the second until an end is changed.

use engine_api::{UtcDateTime, VacationResponse};
use mailcal_viewmodel::automatic_replies::{ReplyBound, ReplyRefusal};

use super::{C, I, act, at, change, fixture, form, reply, set_date, set_time};
use crate::{
    App,
    tests_fakes::{FakeProvider, FakeVacation, jmap_vacation},
};

const START: ReplyBound = ReplyBound::Start;
const END: ReplyBound = ReplyBound::End;

/// An app over an account holding no reply, showing `zone`, the reply switched on with a message.
async fn new_reply(zone: &str) -> (App<FakeProvider>, std::sync::Arc<FakeVacation>) {
    let held = FakeVacation::new(VacationResponse::default(), jmap_vacation());
    let (app, _) = fixture(&held);
    app.set_timezone(zone.to_owned()).await;
    act(&app, I::Opened).await;
    change(&app, C::SetEnabled { enabled: true }).await;
    let html = "<p>Away.</p>".to_owned();
    change(&app, C::SetMessage { html }).await;
    (app, held)
}

fn moment(app: &App<FakeProvider>, bound: ReplyBound) -> (Option<String>, Option<String>) {
    let page = app.automatic_replies_page();
    let shown = match bound {
        ReplyBound::Start => &form(&page).start,
        ReplyBound::End => &form(&page).end,
    };
    (shown.date.clone(), shown.time.clone())
}

fn shows(date: &str, time: &str) -> (Option<String>, Option<String>) {
    (Some(date.to_owned()), Some(time.to_owned()))
}

#[tokio::test]
async fn a_day_and_a_time_on_the_person_s_clock_write_the_window() {
    let (app, held) = new_reply("Europe/Amsterdam").await;

    set_date(&app, START, Some("2026-07-01")).await;
    set_time(&app, START, "09:30").await;
    set_date(&app, END, Some("2026-07-10")).await;
    set_time(&app, END, "17:00").await;
    act(&app, I::Save).await;

    let window = held.held().reply.window;
    assert_eq!(window.start, Some(at(2026, 7, 1, 7, 30)));
    assert_eq!(
        window.end,
        Some(at(2026, 7, 10, 15, 0)),
        "the moment it stops"
    );
    assert_eq!(moment(&app, START), shows("2026-07-01", "09:30"));
    assert_eq!(moment(&app, END), shows("2026-07-10", "17:00"));
}

#[tokio::test]
async fn a_time_not_set_is_midnight_and_a_day_changed_keeps_its_time() {
    let (app, held) = new_reply("Europe/Amsterdam").await;

    set_date(&app, START, Some("2026-07-01")).await;
    assert_eq!(moment(&app, START), shows("2026-07-01", "00:00"));
    set_time(&app, START, "08:15").await;
    set_date(&app, START, Some("2026-07-02")).await;
    assert_eq!(moment(&app, START), shows("2026-07-02", "08:15"));

    // An end with no day shows no time either.
    assert_eq!(moment(&app, END), (None, None));
    act(&app, I::Save).await;
    assert_eq!(held.held().reply.window.start, Some(at(2026, 7, 2, 6, 15)));
    assert_eq!(held.held().reply.window.end, None);
}

#[tokio::test]
async fn a_time_the_clock_skips_is_the_moment_after_and_one_it_shows_twice_the_first() {
    // Summer time starts in Amsterdam at two on the 29th of March 2026, and ends at three on the
    // 25th of October: half past two does not exist on the first day, and exists twice on the
    // second.
    let (app, held) = new_reply("Europe/Amsterdam").await;
    set_date(&app, START, Some("2026-03-29")).await;
    set_time(&app, START, "02:30").await;
    set_date(&app, END, Some("2026-10-25")).await;
    set_time(&app, END, "02:30").await;
    act(&app, I::Save).await;

    let window = held.held().reply.window;
    assert_eq!(
        window.start,
        Some(at(2026, 3, 29, 1, 30)),
        "half past three, summer time"
    );
    assert_eq!(
        window.end,
        Some(at(2026, 10, 25, 0, 30)),
        "the first half past two, still summer time"
    );
}

#[tokio::test]
async fn midnight_where_the_clock_changes_at_midnight_is_where_the_day_starts() {
    // Chile's summer time starts at midnight on Sunday the 6th of September 2026: that day starts
    // at one o'clock.
    let (app, held) = new_reply("America/Santiago").await;
    set_date(&app, START, Some("2026-09-06")).await;
    set_date(&app, END, Some("2026-09-07")).await;
    act(&app, I::Save).await;

    assert_eq!(held.held().reply.window.start, Some(at(2026, 9, 6, 4, 0)));
    assert_eq!(moment(&app, START), shows("2026-09-06", "01:00"));
}

#[tokio::test]
async fn a_window_set_elsewhere_keeps_its_instants_until_an_end_is_changed() {
    // Set in another app from half past nine and thirty seconds on the 1st of July until five on
    // the 10th, Amsterdam time.
    let start = UtcDateTime::new(2026, 7, 1, 7, 30, 30).unwrap();
    let end = at(2026, 7, 10, 15, 0);
    let held = FakeVacation::new(reply("Away", "Back soon.", start, end), jmap_vacation());
    let (app, _) = fixture(&held);
    app.set_timezone("Europe/Amsterdam".to_owned()).await;
    act(&app, I::Opened).await;
    assert_eq!(moment(&app, START), shows("2026-07-01", "09:30"));
    assert_eq!(moment(&app, END), shows("2026-07-10", "17:00"));

    // The day and the time sent back as shown, as pickers do, change nothing.
    set_date(&app, START, Some("2026-07-01")).await;
    set_time(&app, START, "09:30").await;
    set_date(&app, END, Some("2026-07-10")).await;
    set_time(&app, END, "17:00").await;
    assert!(!form(&app.automatic_replies_page()).changed);
    let subject = "Out".to_owned();
    change(&app, C::SetSubject { subject }).await;
    act(&app, I::Save).await;
    assert_eq!(held.held().reply.window.start, Some(start), "to the second");
    assert_eq!(held.held().reply.window.end, Some(end));

    // An end changed is placed to the minute; the other keeps its instant.
    set_time(&app, END, "18:00").await;
    act(&app, I::Save).await;
    assert_eq!(held.held().reply.window.start, Some(start));
    assert_eq!(held.held().reply.window.end, Some(at(2026, 7, 10, 16, 0)));
}

#[tokio::test]
async fn an_end_left_empty_runs_the_reply_on() {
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

    set_date(&app, END, None).await;
    act(&app, I::Save).await;

    assert_eq!(held.held().reply.window.end, None);
    assert_eq!(moment(&app, END), (None, None));
}

#[tokio::test]
async fn an_end_not_after_the_start_holds_save() {
    let held = FakeVacation::new(
        reply(
            "Away",
            "Back soon.",
            at(2026, 7, 1, 9, 0),
            at(2026, 7, 3, 0, 0),
        ),
        jmap_vacation(),
    );
    let (app, _) = fixture(&held);
    act(&app, I::Opened).await;

    set_date(&app, END, Some("2026-06-30")).await;
    let page = app.automatic_replies_page();
    assert_eq!(form(&page).refusal, Some(ReplyRefusal::EndNotAfterStart));
    assert!(!form(&page).can_save);
    act(&app, I::Save).await;
    assert_eq!(held.held().writes.len(), 0);

    // At the start itself it would never be sent; a minute later it is a window.
    set_date(&app, END, Some("2026-07-01")).await;
    set_time(&app, END, "09:00").await;
    assert_eq!(
        form(&app.automatic_replies_page()).refusal,
        Some(ReplyRefusal::EndNotAfterStart)
    );
    set_time(&app, END, "09:01").await;
    assert_eq!(form(&app.automatic_replies_page()).refusal, None);
}

#[tokio::test]
async fn a_day_or_a_time_that_is_not_one_changes_nothing() {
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
        set_date(&app, START, Some(date)).await;
    }
    for time in ["24:00", "9:30", "09:60", "noon", "09:30:00"] {
        set_time(&app, START, time).await;
    }

    assert!(!form(&app.automatic_replies_page()).changed);
    assert_eq!(moment(&app, START), shows("2026-07-01", "00:00"));
}
