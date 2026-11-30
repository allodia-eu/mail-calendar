//! What a folder's list reads from the store: the newest rows **filed in the folder**, not the
//! newest rows of the account with the folder's picked out afterwards. A quiet folder, or a quiet
//! account's inbox, lists its mail however busy the rest of the mail is.

use std::sync::{Arc, Mutex};

use engine_api::{AccountId, MailListRow};
use engine_core::{mail::Message, time::UtcDateTime};
use mailcal_viewmodel::{SnapshotRow, ViewMode};

use crate::{
    Intent, MIN_LOAD_WINDOW,
    tests_fakes::{FakeProvider, account, app, flat_subjects, message, open_folder, threaded},
};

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
async fn a_folder_list_shows_only_its_own_rows_when_the_folder_changes() {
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

/// The keys of the folder's own cached rows, and how many conversation members sit beside them.
fn cached_keys(app: &crate::App<FakeProvider>) -> (Vec<String>, usize) {
    let cache = app.row_cache.lock().unwrap();
    let cached = cache.as_ref().expect("the list is cached");
    let keys = cached
        .rows
        .iter()
        .map(|row| row.mail.key.as_str().to_owned())
        .collect();
    (keys, cached.members.len())
}

#[tokio::test]
async fn a_threaded_folder_completes_its_conversations_and_flat_mode_lists_only_the_folder() {
    let mut inbound = threaded("r1", "a", "Question", "t");
    inbound.received_at = Some(UtcDateTime::new(2026, 3, 1, 9, 0, 0).unwrap());
    let mut reply = threaded("s1", "sent", "Re: Question", "t");
    reply.received_at = Some(UtcDateTime::new(2026, 3, 1, 10, 0, 0).unwrap());
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account(
            "acct-1",
            FakeProvider::with_sent_and_archive(vec![inbound, reply]),
        )],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Threaded)).await;

    let snapshot = app.mailbox_list();
    assert!(
        matches!(snapshot.rows.as_slice(), [SnapshotRow::Thread(row)] if row.message_count == 2),
        "one conversation holding the Sent reply: {:?}",
        snapshot.rows,
    );
    let (keys, members) = cached_keys(&app);
    assert_eq!(
        keys,
        ["r1"],
        "the Sent reply is not one of the folder's rows"
    );
    assert_eq!(members, 1, "it is kept beside them for the live path");

    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    let snapshot = app.mailbox_list();
    assert_eq!(snapshot.total, 1);
    assert_eq!(flat_subjects(&snapshot), vec!["Question"]);
}

#[tokio::test]
async fn mail_arriving_in_another_folder_does_not_displace_the_open_folders_rows() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    let (before, _) = cached_keys(&app);
    assert_eq!(before.len(), MIN_LOAD_WINDOW, "the folder's window is full");

    let arrivals: Vec<Message> = (0..40)
        .map(|index| dated(&format!("new{index}"), "archive", 7, index))
        .collect();
    let account = AccountId::try_from("acct-1").unwrap();
    app.apply_live_mail_delta(&account, &arrivals, &[], 0);

    let (after, _) = cached_keys(&app);
    assert_eq!(after, before, "nothing of the open folder was pushed out");
}

/// A conversation of the inbox (`t`) holding the Sent reply `s1` and, unless `inbox` is empty, the
/// received `r1`, shown as conversations with the folder `a` open.
async fn conversation_app(inbox: &[&str]) -> crate::App<FakeProvider> {
    let mut messages: Vec<Message> = inbox
        .iter()
        .map(|key| {
            let mut received = threaded(key, "a", &format!("Subject {key}"), "t");
            received.received_at = Some(UtcDateTime::new(2026, 3, 1, 9, 0, 0).unwrap());
            received
        })
        .collect();
    if inbox.len() < 2 {
        let mut reply = threaded("s1", "sent", "Re: Question", "t");
        reply.received_at = Some(UtcDateTime::new(2026, 3, 1, 10, 0, 0).unwrap());
        messages.push(reply);
    }
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account(
            "acct-1",
            FakeProvider::with_sent_and_archive(messages),
        )],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Threaded)).await;
    app
}

fn acct() -> AccountId {
    AccountId::try_from("acct-1").unwrap()
}

#[tokio::test]
async fn a_live_message_moving_out_of_the_open_folder_leaves_its_rows() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account(
            "acct-1",
            FakeProvider::with(vec![dated("m1", "a", 2, 1), dated("m2", "a", 2, 2)]),
        )],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder("acct-1", "a")).await;

    app.apply_live_mail_delta(&acct(), &[dated("m2", "archive", 2, 2)], &[], 0);

    assert_eq!(cached_keys(&app), (vec!["m1".to_owned()], 0));
    assert_eq!(flat_subjects(&app.mailbox_list()), vec!["Subject m1"]);
}

#[tokio::test]
async fn a_live_message_moving_into_the_open_folder_joins_its_rows() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account(
            "acct-1",
            FakeProvider::with(vec![dated("m1", "a", 2, 1), dated("m2", "archive", 2, 2)]),
        )],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder("acct-1", "a")).await;

    app.apply_live_mail_delta(&acct(), &[dated("m2", "a", 2, 2)], &[], 0);

    assert_eq!(cached_keys(&app).0, ["m2", "m1"]);
    assert_eq!(
        flat_subjects(&app.mailbox_list()),
        vec!["Subject m2", "Subject m1"]
    );
}

#[tokio::test]
async fn a_conversation_whose_only_row_moves_out_keeps_no_members() {
    let app = conversation_app(&["r1"]).await;
    assert_eq!(cached_keys(&app), (vec!["r1".to_owned()], 1));

    app.apply_live_mail_delta(
        &acct(),
        &[threaded("r1", "archive", "Subject r1", "t")],
        &[],
        0,
    );

    assert_eq!(cached_keys(&app), (Vec::new(), 0));
}

#[tokio::test]
async fn a_member_deleted_live_leaves_its_conversation() {
    let app = conversation_app(&["r1"]).await;

    let reply = engine_api::ProviderKey::new("s1").unwrap();
    app.apply_live_mail_delta(&acct(), &[], &[reply], 0);

    assert_eq!(cached_keys(&app), (vec!["r1".to_owned()], 0));
}

#[tokio::test]
async fn a_sent_reply_arriving_live_joins_the_conversation_on_screen() {
    let app = conversation_app(&["r1", "r2"]).await;
    assert_eq!(cached_keys(&app).1, 0, "no reply yet");

    app.apply_live_mail_delta(
        &acct(),
        &[threaded("s9", "sent", "Re: Question", "t")],
        &[],
        0,
    );

    assert_eq!(cached_keys(&app).1, 1, "kept as a member, not a row");
    assert!(
        matches!(
            app.mailbox_list().rows.as_slice(),
            [SnapshotRow::Thread(row)] if row.message_count == 3
        ),
        "{:?}",
        app.mailbox_list().rows,
    );
}

#[tokio::test]
async fn thread_members_already_among_the_rows_or_read_at_another_depth_are_not_kept() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    let account = AccountId::try_from("acct-1").unwrap();
    let in_view = crate::snapshot::InView::folder(&account, Some("a"));
    let generation = app
        .row_cache_generation
        .load(std::sync::atomic::Ordering::SeqCst);
    let accounts = [account.clone()];
    let held = Arc::clone(&app.row_cache.lock().unwrap().as_ref().unwrap().rows[0]);

    app.keep_thread_members(
        &accounts,
        &in_view,
        generation,
        MIN_LOAD_WINDOW,
        vec![held],
        None,
    );
    assert_eq!(
        cached_keys(&app).1,
        0,
        "a row the cache holds is not also a member"
    );

    let reply = Arc::new(MailListRow::project(
        &account,
        &message("s1", "sent", "Reply"),
    ));
    app.keep_thread_members(
        &accounts,
        &in_view,
        generation,
        MIN_LOAD_WINDOW * 2,
        vec![Arc::clone(&reply)],
        None,
    );
    assert_eq!(
        cached_keys(&app).1,
        0,
        "a cache shallower than the read that found them holds less than was asked"
    );

    // A cache read deeper than the caller asked still serves it, so its members are kept.
    app.keep_thread_members(
        &accounts,
        &in_view,
        generation,
        MIN_LOAD_WINDOW / 2,
        vec![reply.clone()],
        None,
    );
    assert_eq!(
        cached_keys(&app).1,
        1,
        "kept: the cache is deeper than the read that found them"
    );
    app.keep_thread_members(
        &accounts,
        &in_view,
        generation,
        MIN_LOAD_WINDOW,
        vec![reply],
        None,
    );
    assert_eq!(
        cached_keys(&app).1,
        1,
        "kept once, however often it is offered"
    );
}

#[tokio::test]
async fn a_folder_page_for_an_agent_lists_a_quiet_folder() {
    let mut messages = busy_mail("a");
    messages.extend((0..3).map(|index| dated(&format!("quiet{index}"), "quiet", 1, index)));
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(messages))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    let account = AccountId::try_from("acct-1").unwrap();

    let page = app
        .query_folder_page(&account, Some("quiet"), false, 0, 20)
        .await;

    assert_eq!(page.total, 3);
    assert!(!page.windowed, "the folder was read to its end");
}

#[tokio::test]
async fn a_folder_key_no_mailbox_can_have_lists_nothing_and_claims_no_unreachable_mail() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;

    let page = app.query_folder_page(&acct(), Some(""), false, 0, 20).await;

    assert_eq!(page.total, 0);
    assert!(!page.windowed);
}

// A `ShowMore` step inside one load window reads the store for the conversations of the rows
// once: the next step reuses them from the cache.

fn completed(app: &crate::App<crate::tests_fakes::FakeProvider>) -> bool {
    app.row_cache.lock().unwrap().as_ref().unwrap().completed
}

#[tokio::test]
async fn a_conversation_read_once_is_kept_complete_for_the_next_page() {
    let app = conversation_app(&["r1"]).await;
    assert!(
        completed(&app),
        "the threaded load completed its conversations"
    );

    app.dispatch(Intent::ShowMore).await;

    assert!(completed(&app), "the step reused the same load");
    assert_eq!(cached_keys(&app), (vec!["r1".to_owned()], 1));
    assert!(
        matches!(
            app.mailbox_list().rows.as_slice(),
            [SnapshotRow::Thread(row)] if row.message_count == 2
        ),
        "the Sent reply still completes the conversation: {:?}",
        app.mailbox_list().rows,
    );
}

#[tokio::test]
async fn a_live_splice_makes_the_conversations_be_read_again() {
    let app = conversation_app(&["r1"]).await;

    app.apply_live_mail_delta(&acct(), &[threaded("r2", "a", "Other", "u")], &[], 0);
    assert!(
        !completed(&app),
        "a spliced row's conversation was never completed"
    );

    app.dispatch(Intent::ShowMore).await;
    assert!(
        completed(&app),
        "the step read them and marked the load complete again"
    );
}

#[tokio::test]
async fn a_folder_larger_than_the_load_window_reports_its_true_count_from_the_first_snapshot() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(open_folder("acct-1", "a")).await;

    let first = app.mailbox_list();
    assert_eq!(first.total, MIN_LOAD_WINDOW + 100);
    app.dispatch(Intent::ShowMore).await;
    assert_eq!(app.mailbox_list().total, MIN_LOAD_WINDOW + 100);
}

#[tokio::test]
async fn the_unified_inbox_reports_the_inboxes_true_count_from_the_first_snapshot() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(Intent::SelectAccount(None)).await;

    assert_eq!(app.mailbox_list().total, MIN_LOAD_WINDOW + 100);
}
