//! A folder's count is taken on its own: what follows a list on screen (a change sent, a folder
//! downloaded) does not wait for it, and one nobody needs any more is not taken
//! (`docs/folder-pane.md`, rule 36).

use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use engine_api::{AccountId, Engine};
use engine_core::{ids::MailboxId, mail::Message};
use mailcal_rules::ListFilter;
use mailcal_viewmodel::ViewMode;

use crate::{
    App, FolderRef, Intent, MIN_LOAD_WINDOW, Scope,
    folder_counts::Known,
    tests_fakes::{
        FakeProvider, ObservingConnector, account, app, app_on, app_with_connector, message, msg,
        open_folder,
    },
};

/// `count` messages in the inbox, `a`.
fn inbox_of(count: usize) -> Vec<Message> {
    (0..count)
        .map(|index| message(&format!("m{index:03}"), "a", "Subject"))
        .collect()
}

/// Has the counts asked for and never started, as when each takes for ever; the test takes them
/// by hand. Returns how often one was asked for.
fn counting_by_hand(app: &App<FakeProvider>) -> Arc<AtomicUsize> {
    let asked = Arc::new(AtomicUsize::new(0));
    let runner = Arc::clone(&asked);
    app.set_list_count_runner(move || {
        runner.fetch_add(1, Ordering::SeqCst);
    });
    asked
}

fn counted(app: &App<FakeProvider>, folder: &str) -> bool {
    let account = AccountId::try_from("acct-1").unwrap();
    let folder = MailboxId::try_from(folder).unwrap();
    app.folder_counts.folder(&account, &folder) != Known::Unknown
}

/// The unified flat list over more messages than one load reads, its count still to be taken.
async fn uncounted(provider: FakeProvider) -> (App<FakeProvider>, Arc<AtomicUsize>) {
    let app = app(vec![account("acct-1", provider)], &Arc::default());
    let asked = counting_by_hand(&app);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    assert_eq!(asked.load(Ordering::SeqCst), 1, "asked for once");
    assert!(!app.mailbox_list().total_is_exact);
    (app, asked)
}

#[tokio::test]
async fn a_change_reaches_the_server_before_the_list_is_counted() {
    let provider = FakeProvider::with(inbox_of(600));
    let edits = provider.edits();
    let (app, _) = uncounted(provider).await;

    app.dispatch(Intent::MarkRead {
        message: msg("acct-1", "m000"),
        read: true,
    })
    .await;

    assert_eq!(edits.lock().unwrap().len(), 1);
    assert!(!counted(&app, "a"), "no count was waited for");

    app.run_list_counts().await;
    let list = app.mailbox_list();
    assert_eq!((list.total, list.total_is_exact), (600, true));
}

#[tokio::test]
async fn an_empty_folder_starts_its_download_while_another_is_counted() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let connector = ObservingConnector::new(
        "archive",
        vec![message("c1", "archive", "Archived report")],
        &surfaces,
    );
    let connected = connector.published_before_connect();
    let app = app_with_connector(
        vec![account(
            "acct-1",
            FakeProvider::imap_inbox(inbox_of(600), &["archive"]),
        )],
        connector,
        &surfaces,
    );
    let asked = counting_by_hand(&app);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    assert_eq!(
        asked.load(Ordering::SeqCst),
        1,
        "the inbox is being counted"
    );

    app.dispatch(open_folder("acct-1", "archive")).await;

    assert!(connected.lock().unwrap().is_some(), "the server was asked");
    assert_eq!(app.mailbox_list().rows.len(), 1, "and its mail is here");
    assert!(!counted(&app, "a"));
}

#[tokio::test]
async fn a_folder_that_was_left_is_not_walked() {
    let mut messages = inbox_of(600);
    messages.push(message("c1", "archive", "Archived report"));
    let (app, _) = uncounted(FakeProvider::with(messages)).await;

    app.dispatch(open_folder("acct-1", "archive")).await;
    app.run_list_counts().await;

    assert!(!counted(&app, "a"));
}

/// Left after the count was handed out, and before the walk began.
#[tokio::test]
async fn a_count_already_taken_up_ends_where_the_list_was_left() {
    let (app, _) = uncounted(FakeProvider::with(inbox_of(600))).await;
    app.choose_scope(Scope::Folder(FolderRef {
        account: AccountId::try_from("acct-1").unwrap(),
        key: "archive".to_owned(),
    }));

    app.run_list_counts().await;

    assert!(!counted(&app, "a"));
}

#[tokio::test]
async fn a_list_whose_counts_all_stand_asks_for_none() {
    let (app, asked) = uncounted(FakeProvider::with(inbox_of(600))).await;
    app.run_list_counts().await;

    app.dispatch(open_folder("acct-1", "a")).await;

    assert_eq!(app.mailbox_list().total, 600);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_filtered_list_that_was_left_is_not_counted() {
    let (app, asked) = uncounted(FakeProvider::with(inbox_of(600))).await;
    app.run_list_counts().await;
    app.dispatch(Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;
    assert_eq!(asked.load(Ordering::SeqCst), 2);

    app.dispatch(Intent::SetListFilter(None)).await;
    app.run_list_counts().await;

    let list = app.mailbox_list();
    assert_eq!((list.total, list.total_is_exact), (600, true));
}

/// Renames a table a count reads and no list does, or puts it back.
fn rename(path: &Path, from: &str, to: &str) {
    rusqlite::Connection::open(path)
        .unwrap()
        .execute_batch(&format!("ALTER TABLE {from} RENAME TO {to}"))
        .unwrap();
}

#[tokio::test]
async fn a_failed_count_leaves_the_list_asking_for_more_and_is_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mail.sqlite");
    let app = app_on(
        Engine::open(&path).unwrap(),
        vec![account("acct-1", FakeProvider::with(inbox_of(600)))],
        &Arc::default(),
    );
    let asked = counting_by_hand(&app);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;

    rename(&path, "sync_scope", "sync_scope_gone");
    app.run_list_counts().await;
    rename(&path, "sync_scope_gone", "sync_scope");

    let list = app.mailbox_list();
    assert!(!counted(&app, "a"), "the count failed");
    assert_eq!((list.total, list.total_is_exact), (MIN_LOAD_WINDOW, false));
    assert!(list.rows.len() < list.total, "more can be asked for");

    app.rebuild_snapshot().await;
    assert_eq!(asked.load(Ordering::SeqCst), 2, "the next list asks again");
    app.run_list_counts().await;
    assert_eq!(app.mailbox_list().total, 600);
}
