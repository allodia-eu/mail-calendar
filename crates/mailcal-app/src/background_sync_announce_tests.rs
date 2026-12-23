//! Settings → Notifications: what a pass announces while new-mail notifications are off, and
//! after they are turned on again.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_core::{ids::MessageIdHeader, mail::Message};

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

/// A message in the Inbox, stamped with `like`'s own second.
fn same_second(id: &str, like: &Message) -> Message {
    let mut message = fakes::message(id, "a", id);
    message.received_at = like.received_at;
    message
}

/// `message` with `owned` as its `Message-ID`.
fn named(mut message: Message, owned: &str) -> Message {
    message.envelope.message_id = vec![MessageIdHeader::new(owned).unwrap()];
    message
}

#[tokio::test]
async fn a_message_of_the_second_a_pass_already_saw_is_announced() {
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let path = scratch.path().join("preferences.toml");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let (seed, first) = (received("seed", 3), received("first", 2));
    let second = same_second("second", &first);
    let provider = fakes::FakeProvider::with(vec![seed.clone()]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(
        vec![fakes::account("acct-1", provider)],
        path.clone(),
        &surfaces,
    );
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);

    late.lock().unwrap().push(first.clone());
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["first"]);
    late.lock().unwrap().push(second.clone());
    assert_eq!(
        announced(&app.run_background_sync(BUDGET).await),
        ["second"],
        "it arrived after the pass, in the second the pass had already reached",
    );
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
    drop(app);

    // Relaunched, over an Inbox holding all three.
    let provider = fakes::FakeProvider::with(vec![seed, first.clone(), second]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(vec![fakes::account("acct-1", provider)], path, &surfaces);
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
    late.lock().unwrap().push(same_second("third", &first));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["third"]);
}

#[tokio::test]
async fn a_message_back_in_the_inbox_under_another_key_is_not_announced_again() {
    // An archive undone on IMAP: the server files the message under a new key, with its own date.
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = fakes::FakeProvider::with(vec![received("seed", 3)]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(
        vec![fakes::account("acct-1", provider)],
        scratch.path().join("preferences.toml"),
        &surfaces,
    );
    app.run_background_sync(BUDGET).await;
    let arrived = named(received("uid-7", 2), "note@example.com");
    late.lock().unwrap().push(arrived.clone());
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), ["uid-7"]);

    late.lock()
        .unwrap()
        .push(named(same_second("uid-9", &arrived), "note@example.com"));
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);
}

#[tokio::test]
async fn a_file_that_holds_the_instant_alone_announces_nothing_of_that_second() {
    // Written by a release that kept no more than the instant, whose pass announced `seen`.
    let scratch = tempfile::tempdir().expect("a scratch directory");
    let path = scratch.path().join("preferences.toml");
    let seen = received("seen", 2);
    std::fs::write(
        &path,
        format!(
            "[notify_marks]\nacct-1 = \"{}\"\n",
            seen.received_at.unwrap()
        ),
    )
    .expect("write the file");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let provider = fakes::FakeProvider::with(vec![seen.clone()]);
    let late = provider.late_delivery();
    let app = fakes::app_with_prefs(vec![fakes::account("acct-1", provider)], path, &surfaces);
    assert_eq!(announced(&app.run_background_sync(BUDGET).await), [""; 0]);

    late.lock().unwrap().push(same_second("after", &seen));
    assert_eq!(
        announced(&app.run_background_sync(BUDGET).await),
        ["after"],
        "from the first pass on, the second's messages are known",
    );
}
