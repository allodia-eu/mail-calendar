//! What a folder's list reads from the store: the newest rows **filed in the folder**, not the
//! newest rows of the account with the folder's picked out afterwards. A quiet folder, or a quiet
//! account's inbox, lists its mail however busy the rest of the mail is.

use std::sync::{Arc, Mutex};

use engine_core::{mail::Message, time::UtcDateTime};

use super::{Intent, MIN_LOAD_WINDOW};
use crate::tests_fakes::{FakeProvider, account, app, flat_subjects, message, open_folder};

/// A message in `mailbox` delivered `hours_after_start` hours into `month` of 2026.
fn dated(id: &str, mailbox: &str, month: u8, hours_after_start: usize) -> Message {
    let mut message = message(id, mailbox, &format!("Subject {id}"));
    let day = u8::try_from(1 + hours_after_start / 24).expect("a day of the month");
    let hour = u8::try_from(hours_after_start % 24).expect("an hour");
    message.received_at =
        Some(UtcDateTime::new(2026, month, day, hour, 0, 0).expect("a valid instant"));
    message
}

/// More messages than one load window, all newer than anything in a quiet folder.
fn busy_mail(mailbox: &str) -> Vec<Message> {
    (0..MIN_LOAD_WINDOW + 100)
        .map(|index| dated(&format!("busy{index}"), mailbox, 6, index))
        .collect()
}

#[tokio::test]
async fn a_quiet_folder_older_than_the_accounts_newest_window_lists_its_mail() {
    let mut messages = busy_mail("a");
    messages.extend((0..3).map(|index| dated(&format!("quiet{index}"), "quiet", 1, index)));
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(messages))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;

    app.dispatch(open_folder("acct-1", "quiet")).await;

    let snapshot = app.mailbox_list();
    assert_eq!(snapshot.total, 3, "the folder's three messages are listed");
    assert_eq!(
        flat_subjects(&snapshot),
        vec!["Subject quiet2", "Subject quiet1", "Subject quiet0"],
    );
    assert_eq!(snapshot.empty_reason, None);
}

#[tokio::test]
async fn a_quiet_accounts_inbox_is_not_drowned_by_a_busy_accounts_other_folders() {
    let quiet: Vec<Message> = (0..3)
        .map(|index| dated(&format!("quiet{index}"), "a", 1, index))
        .collect();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![
            account("busy", FakeProvider::with(busy_mail("elsewhere"))),
            account("calm", FakeProvider::with(quiet)),
        ],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;

    app.dispatch(Intent::SelectAccount(None)).await;

    assert_eq!(
        flat_subjects(&app.mailbox_list()),
        vec!["Subject quiet2", "Subject quiet1", "Subject quiet0"],
        "the unified inbox lists the quiet account's mail, and none of the other folders'",
    );
}

#[tokio::test]
async fn switching_folders_never_serves_the_previous_folders_rows() {
    let messages = vec![
        dated("a1", "a", 2, 1),
        dated("a2", "a", 2, 2),
        dated("b1", "b", 1, 1),
    ];
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(messages))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;

    app.dispatch(open_folder("acct-1", "a")).await;
    assert_eq!(
        flat_subjects(&app.mailbox_list()),
        vec!["Subject a2", "Subject a1"]
    );
    app.dispatch(open_folder("acct-1", "b")).await;
    assert_eq!(flat_subjects(&app.mailbox_list()), vec!["Subject b1"]);
    app.dispatch(open_folder("acct-1", "a")).await;
    assert_eq!(
        flat_subjects(&app.mailbox_list()),
        vec!["Subject a2", "Subject a1"]
    );
}
