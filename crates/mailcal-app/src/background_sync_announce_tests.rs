//! What a pass announces: nothing while new-mail notifications are off, and each message once,
//! whatever its sender dated it.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_core::{mail::Message, time::UtcDateTime};

use super::moved_mark;
use crate::{Surface, tests_fakes as fakes};

const BUDGET: Duration = Duration::from_secs(5);

/// A message received `hours_ago`, inside the sync window whatever today is.
fn received(id: &str, hours_ago: i64) -> Message {
    let at = time::OffsetDateTime::now_utc() - time::Duration::hours(hours_ago);
    let mut message = fakes::message(id, "a", id);
    message.received_at = Some(
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            at.year(),
            u8::from(at.month()),
            at.day(),
            at.hour(),
            at.minute(),
            at.second()
        )
        .parse()
        .unwrap(),
    );
    message
}

fn announced(pass: &super::BackgroundNewMail) -> Vec<&str> {
    pass.accounts
        .iter()
        .flat_map(|account| account.messages.iter())
        .map(|preview| preview.message_key.as_str())
        .collect()
}

#[tokio::test]
async fn mail_that_arrives_while_notifications_are_off_is_never_announced() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = fakes::FakeProvider::with(vec![received("m1", 3)]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(
        vec![fakes::account("acct-1", provider)],
        scratch.path().join("preferences.toml"),
        &surfaces,
    );
    assert!(
        app.new_mail_notifications(),
        "on until someone turns them off"
    );
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);

    app.set_new_mail_notifications(false).await;
    assert!(matches!(
        surfaces.lock().unwrap().last(),
        Some(Surface::Settings)
    ));
    late.lock().unwrap().push(received("m2", 2));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);

    app.set_new_mail_notifications(true).await;
    late.lock().unwrap().push(received("m3", 1));
    assert_eq!(
        announced(&app.run_background_sync(BUDGET).await),
        ["m3"],
        "m2 arrived while they were off, so it counts as seen",
    );
}

#[tokio::test]
async fn a_message_dated_ahead_by_its_sender_does_not_silence_the_mail_after_it() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = fakes::FakeProvider::with(vec![received("m1", 3)]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(
        vec![fakes::account("acct-1", provider)],
        scratch.path().join("preferences.toml"),
        &surfaces,
    );
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);

    // The server gave no arrival that can be read, and the sender's clock is a year ahead.
    let mut ahead = received("ahead", -24 * 365);
    ahead.sent_at = ahead.received_at.take();
    late.lock().unwrap().push(ahead.clone());
    assert_eq!(
        announced(&app.run_background_sync(BUDGET).await),
        ["ahead"],
        "it arrived now"
    );
    late.lock().unwrap().push(ahead);
    assert_eq!(
        announced(&app.run_background_sync(BUDGET).await),
        [""; 0],
        "and only once, though the server reports it again"
    );

    late.lock().unwrap().push(received("next", -1));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["next"]);
}

/// The mark of a device that met a message its sender dated years ahead, written before a message
/// without a readable arrival counted as arriving when it was stored.
#[tokio::test]
async fn a_mark_left_years_ahead_does_not_silence_an_account_for_good() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let path = scratch.path().join("preferences.toml");
    std::fs::write(&path, "[notify_marks]\nacct-1 = \"2093-01-01T00:00:00Z\"\n").unwrap();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = fakes::FakeProvider::with(vec![received("m1", 3)]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(vec![fakes::account("acct-1", provider)], path, &surfaces);
    assert_eq!(
        announced(&app.run_background_sync(BUDGET).await),
        [""; 0],
        "what is there already is not new"
    );

    late.lock().unwrap().push(received("m2", -1));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["m2"]);
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
}

/// A server whose clock is ahead of the device's dates mail in the device's future. The mark that
/// mail leaves is right, and holds.
#[tokio::test]
async fn mail_the_server_dates_ahead_is_announced_once() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = fakes::FakeProvider::with(vec![received("m1", 3)]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(
        vec![fakes::account("acct-1", provider)],
        scratch.path().join("preferences.toml"),
        &surfaces,
    );
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
    late.lock().unwrap().push(received("m2", -2));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["m2"]);
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
    late.lock().unwrap().push(received("m3", -3));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["m3"]);
}

#[test]
fn a_mark_goes_back_only_from_a_future_that_holds_no_mail() {
    let day = |day: u8| UtcDateTime::new(2026, 6, day, 12, 0, 0).unwrap();
    let now = day(10);
    for (mark, high_water, expected) in [
        // At or before now, a mark only ever moves on.
        (day(5), Some(day(6)), Some(day(6))),
        (day(5), Some(day(5)), None),
        (day(5), Some(day(4)), None),
        (day(5), None, None),
        // Ahead of now with its mail held, or moving on to mail held there: it stands.
        (day(12), Some(day(12)), None),
        (day(12), Some(day(13)), Some(day(13))),
        // Ahead of now with nothing there: back to now, and never behind mail already held.
        (day(20), Some(day(6)), Some(now)),
        (day(20), Some(day(12)), Some(day(12))),
        (day(20), None, Some(now)),
    ] {
        assert_eq!(
            moved_mark(mark, high_water, now),
            expected,
            "{mark} {high_water:?}"
        );
    }
}

#[tokio::test]
async fn turning_notifications_off_survives_a_relaunch() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let path = scratch.path().join("preferences.toml");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = fakes::app_with_prefs(Vec::new(), path.clone(), &surfaces);
    app.set_new_mail_notifications(false).await;
    assert!(app.settle_preferences_within(Duration::from_secs(5)));
    drop(app);

    let reopened = fakes::app_with_prefs(Vec::new(), path, &surfaces);
    assert!(!reopened.new_mail_notifications());
}

#[tokio::test(flavor = "multi_thread")]
#[allow(
    clippy::await_holding_lock,
    reason = "the held disk is what the test is about"
)]
async fn a_pass_returns_once_every_change_before_it_is_on_disk() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = Arc::new(fakes::app_with_prefs(
        Vec::new(),
        scratch.path().join("preferences.toml"),
        &surfaces,
    ));
    let held = app.prefs.hold_disk();
    app.set_new_mail_notifications(false).await;
    let pass = tokio::spawn({
        let app = Arc::clone(&app);
        async move { app.collect_cached_new_mail().await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !pass.is_finished(),
        "a pass waits for what is still to be written"
    );
    drop(held);
    pass.await.expect("the pass ends");
    assert!(app.settle_preferences_within(Duration::ZERO));
}
