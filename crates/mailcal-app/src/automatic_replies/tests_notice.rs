//! The notice that a reply is being sent (`docs/automatic-replies.md` rules 14 to 16): raised and
//! lowered at the window's edges by a timer the core asks for, dismissed until the reply changes
//! across a restart, and Turn off.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_api::UtcDateTime;
use mailcal_viewmodel::automatic_replies::{ReplyChangeKind, ReplyResult};

use super::{C, I, act, at, change, form, holiday, reply};
use crate::{
    App, Surface,
    preferences_file::ScratchPreferences,
    tests_fakes::{FakeProvider, FakeVacation, account, app_with_prefs, jmap_vacation},
};

pub(super) type Asked = Arc<Mutex<Vec<(Duration, u64)>>>;

/// An app over `held` whose clock reads `clock` and whose timers are recorded in `asked`.
pub(super) fn clocked(
    held: &Arc<FakeVacation>,
    clock: &Arc<Mutex<UtcDateTime>>,
    prefs: &ScratchPreferences,
) -> (App<FakeProvider>, Asked, Arc<Mutex<Vec<Surface>>>) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app_with_prefs(
        vec![account(
            "jmap",
            FakeProvider::new().with_vacation(Arc::clone(held)),
        )],
        prefs.path(),
        &surfaces,
    );
    let read = Arc::clone(clock);
    app.set_automatic_replies_clock(move || Some(*read.lock().unwrap()));
    let asked: Asked = Arc::default();
    let record = Arc::clone(&asked);
    app.set_automatic_replies_timer(move |after, generation| {
        record.lock().unwrap().push((after, generation));
    });
    (app, asked, surfaces)
}

pub(super) fn sending(app: &App<FakeProvider>) -> Vec<String> {
    app.automatic_replies_sending()
        .into_iter()
        .map(|sending| sending.account_id)
        .collect()
}

#[tokio::test]
async fn the_notice_is_raised_and_lowered_at_the_window_edges_by_a_timer() {
    let held = holiday();
    let clock = Arc::new(Mutex::new(at(2026, 6, 30, 22, 0)));
    let prefs = ScratchPreferences::new();
    let (app, asked, surfaces) = clocked(&held, &clock, &prefs);

    act(&app, I::Opened).await;

    assert_eq!(sending(&app), Vec::<String>::new());
    let (after, generation) = *asked.lock().unwrap().last().unwrap();
    assert_eq!(
        after,
        Duration::from_hours(2),
        "a timer to the window's start"
    );

    *clock.lock().unwrap() = at(2026, 7, 1, 0, 0);
    surfaces.lock().unwrap().clear();
    app.automatic_replies_timer_fired(generation);

    assert_eq!(sending(&app), ["jmap"]);
    assert!(surfaces.lock().unwrap().contains(&Surface::Notices));
    assert!(form(&app.automatic_replies_page()).sending_now);
    let (after, generation) = *asked.lock().unwrap().last().unwrap();
    assert_eq!(after, Duration::from_hours(240), "then one to its end");

    // A timer asked for before the last does nothing.
    surfaces.lock().unwrap().clear();
    app.automatic_replies_timer_fired(generation - 1);
    assert!(surfaces.lock().unwrap().is_empty());

    *clock.lock().unwrap() = at(2026, 7, 11, 0, 0);
    let timers = asked.lock().unwrap().len();
    app.automatic_replies_timer_fired(generation);

    assert_eq!(sending(&app), Vec::<String>::new());
    assert_eq!(
        asked.lock().unwrap().len(),
        timers,
        "no edge is left to wait for"
    );
}

#[tokio::test]
async fn a_dismissal_survives_a_restart_and_ends_when_the_reply_changes() {
    let held = holiday();
    let clock = Arc::new(Mutex::new(at(2026, 7, 2, 9, 0)));
    let prefs = ScratchPreferences::new();
    {
        let (app, _, surfaces) = clocked(&held, &clock, &prefs);
        act(&app, I::Opened).await;
        let [shown] = app.automatic_replies_sending().try_into().unwrap();
        assert!(!app.dismiss_automatic_reply("jmap", "another reply"));
        surfaces.lock().unwrap().clear();

        assert!(app.dismiss_automatic_reply("jmap", &shown.fingerprint));

        assert_eq!(sending(&app), Vec::<String>::new());
        assert!(surfaces.lock().unwrap().contains(&Surface::Notices));
        app.settle_preferences();
    }
    let on_disk = mailcal_account::load_preferences(prefs.path());
    let fingerprint = &on_disk.dismissed_automatic_replies["jmap"];
    assert!(
        !fingerprint.contains("Back"),
        "no word of the reply is stored"
    );

    // Relaunched: still dismissed.
    let (app, ..) = clocked(&held, &clock, &prefs);
    act(&app, I::Opened).await;
    assert_eq!(sending(&app), Vec::<String>::new());

    // Other words are another reply.
    held.changed_elsewhere(reply(
        "Away",
        "Back on the 12th.",
        at(2026, 7, 1, 0, 0),
        at(2026, 7, 12, 0, 0),
    ));
    act(&app, I::Refresh).await;
    assert_eq!(sending(&app), ["jmap"]);
}

#[tokio::test]
async fn a_reply_seen_switched_off_comes_back_on_with_its_notice() {
    let held = holiday();
    let clock = Arc::new(Mutex::new(at(2026, 7, 2, 9, 0)));
    let prefs = ScratchPreferences::new();
    let (app, ..) = clocked(&held, &clock, &prefs);
    act(&app, I::Opened).await;
    let fingerprint = app.automatic_replies_sending()[0].fingerprint.clone();
    app.dismiss_automatic_reply("jmap", &fingerprint);

    let on = held.held().reply.clone();
    held.changed_elsewhere(on.clone().turned_off());
    act(&app, I::Refresh).await;
    held.changed_elsewhere(on);
    act(&app, I::Refresh).await;

    assert_eq!(
        sending(&app),
        ["jmap"],
        "turned off and on again is another reply"
    );
}

#[tokio::test]
async fn turn_off_from_the_notice_writes_the_reply_as_read_switched_off() {
    let held = holiday();
    let clock = Arc::new(Mutex::new(at(2026, 7, 2, 9, 0)));
    let prefs = ScratchPreferences::new();
    let (app, ..) = clocked(&held, &clock, &prefs);
    act(&app, I::Opened).await;
    change(
        &app,
        C::SetSubject {
            subject: "Typed, not saved".to_owned(),
        },
    )
    .await;

    assert!(app.automatic_replies_intent(I::TurnOff {
        account: "jmap".to_owned()
    }));
    assert!(
        app.automatic_replies_sending()[0].turning_off,
        "its button runs"
    );
    app.run_automatic_replies().await;

    let written = held.held().writes[0].clone();
    assert!(!written.enabled);
    assert_eq!(
        written.reply.subject.as_deref(),
        Some("Away"),
        "the reply as read"
    );
    assert_eq!(written.window.start, Some(at(2026, 7, 1, 0, 0)));
    assert_eq!(sending(&app), Vec::<String>::new());
    let page = app.automatic_replies_page();
    let outcome = page.outcome.clone().unwrap();
    assert_eq!(outcome.change, ReplyChangeKind::TurnOff);
    assert_eq!(outcome.result, ReplyResult::Saved { rules: None });
    let shown = form(&page);
    assert!(!shown.enabled, "the form is switched off too");
    assert_eq!(
        shown.subject.as_deref(),
        Some("Typed, not saved"),
        "and keeps what was typed"
    );

    // Off already: nothing to turn off.
    assert!(!app.automatic_replies_intent(I::TurnOff {
        account: "jmap".to_owned()
    }));
}

#[tokio::test]
async fn an_account_is_read_when_it_connects_and_the_runner_starts_it() {
    let held = FakeVacation::new(
        reply(
            "Away",
            "Back soon.",
            at(2026, 7, 1, 0, 0),
            at(2026, 7, 11, 0, 0),
        ),
        jmap_vacation(),
    );
    let clock = Arc::new(Mutex::new(at(2026, 7, 2, 9, 0)));
    let prefs = ScratchPreferences::new();
    let (app, ..) = clocked(&held, &clock, &prefs);
    app.automatic_replies_account_changed(&engine_api::AccountId::try_from("jmap").unwrap());
    assert_eq!(held.held().reads, 0, "nothing runs it yet");

    let started = Arc::new(Mutex::new(0));
    let count = Arc::clone(&started);
    app.set_automatic_replies_runner(move || *count.lock().unwrap() += 1);

    assert_eq!(*started.lock().unwrap(), 1, "the runner starts what waited");
    app.run_automatic_replies().await;
    assert_eq!(sending(&app), ["jmap"]);
}
