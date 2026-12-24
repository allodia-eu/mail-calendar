//! What a pass announces: nothing while new-mail notifications are off, and each message once,
//! whatever its sender dated it.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_api::Engine;
use engine_core::{mail::Message, time::UtcDateTime};

use super::{moved_mark, within_reach};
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
    let relaunched = |mail: Vec<Message>| {
        let provider = fakes::FakeProvider::with(mail);
        fakes::app_with_prefs(
            vec![fakes::account("acct-1", provider)],
            path.clone(),
            &surfaces,
        )
    };
    let app = relaunched(vec![received("m1", 3)]);
    assert_eq!(
        announced(&app.run_background_sync(BUDGET).await),
        [""; 0],
        "what is there already is not new"
    );
    drop(app);

    // A mark that was not saved would be brought back again here, past `m2`.
    let app = relaunched(vec![received("m1", 3), received("m2", -1)]);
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

/// A migration tool can file a message with an arrival years ahead, which is then the server's
/// word.
#[tokio::test]
async fn mail_the_server_dates_years_ahead_is_not_announced_and_silences_nothing() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = fakes::FakeProvider::with(vec![received("m1", 3)]);
    let late = provider.late_delivery();
    let app = fakes::app(vec![fakes::account("acct-1", provider)], &surfaces);
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);

    late.lock().unwrap().push(received("migrated", -24 * 365));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
    late.lock().unwrap().push(received("m2", -1));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["m2"]);
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
}

/// A device that starts with its clock years behind sees all its mail in the future. The marks
/// it kept from before are right, and must still be there once the clock is.
#[test]
fn a_clock_behind_all_the_mail_there_is_judges_none_of_it() {
    let row =
        |id: &str, date: Option<&str>| super::tests::msg(id, "inbox", "a@test.local", id, date);
    let reach = |rows: Vec<engine_api::MailListRow>, now: &str| {
        within_reach(rows, now.parse().unwrap()).map(|rows| {
            rows.iter()
                .map(|row| row.mail.key.as_str().to_owned())
                .collect::<Vec<_>>()
        })
    };
    let mail = || {
        vec![
            row("years", Some("2093-01-01T00:00:00Z")),
            row("hours", Some("2026-06-11T11:59:59Z")),
            row("past", Some("2026-06-09T12:00:00Z")),
            row("undated", None),
        ]
    };
    assert_eq!(
        reach(mail(), "2026-06-10T12:00:00Z").unwrap(),
        ["hours", "past", "undated"]
    );
    assert_eq!(reach(mail(), "1970-01-01T00:00:00Z"), None);
    assert_eq!(reach(Vec::new(), "1970-01-01T00:00:00Z").unwrap(), [""; 0]);
}

/// The mark is ahead of now, as a server's clock minutes ahead leaves it, when one read fails. An
/// inbox taken for empty then would bring the mark back and announce the same message again.
#[tokio::test]
async fn mail_that_cannot_be_read_leaves_the_mark_where_it_is() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let store = scratch.path().join("mail.sqlite");
    let rename = |from: &str, to: &str| {
        rusqlite::Connection::open(&store)
            .unwrap()
            .execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .unwrap();
    };
    let provider = fakes::FakeProvider::with(vec![received("m1", 3)]);
    let late = provider.late_delivery();
    let app = fakes::app_on(
        Engine::open(&store).unwrap(),
        vec![fakes::account("acct-1", provider)],
        &Arc::default(),
    );
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
    late.lock().unwrap().push(received("m2", -1));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["m2"]);

    rename("message", "message_away");
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
    rename("message_away", "message");
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
}

#[test]
fn a_mark_goes_back_only_from_a_future_that_holds_no_mail() {
    let hour = |hour: u8| UtcDateTime::new(2026, 6, 10, hour, 0, 0).unwrap();
    let now = hour(10);
    for (mark, high_water, expected) in [
        // At or before now, a mark only ever moves on.
        (hour(5), Some(hour(6)), Some(hour(6))),
        (hour(5), Some(hour(5)), None),
        (hour(5), Some(hour(4)), None),
        (hour(5), None, None),
        // Ahead of now with its mail held, or moving on to mail held there: it stands.
        (hour(12), Some(hour(12)), None),
        (hour(12), Some(hour(13)), Some(hour(13))),
        // Ahead of now with nothing there: back to now, and never behind mail already held.
        (hour(20), Some(hour(6)), Some(now)),
        (hour(20), Some(hour(12)), Some(hour(12))),
        (hour(20), None, Some(now)),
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
