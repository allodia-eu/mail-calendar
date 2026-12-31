//! What the feed shows of messages moved away: gone at once, across a restart, and back only when
//! the server refused or a sync says so.
//!
//! A restart is a second app over the same store file, taken through the steps the boot path runs,
//! with the account not connected.

use std::{path::Path, sync::atomic::Ordering};

use engine_api::Engine;
use engine_core::mail::Message;

use super::{
    ListFeedMode,
    host_fake::{Host, at, drawn, feeding, key},
};
use crate::{
    App, FolderIntent, FolderRef, Intent, RowRef,
    tests_fakes::{
        EditAnswer, FakeProvider, account, account_with, message, msg, open_folder, thread_ref,
        threaded,
    },
};

const ACCOUNT: &str = "acct-1";

fn mail() -> Vec<Message> {
    vec![
        at(threaded("m1", "a", "First", "t1"), 1),
        at(threaded("m2", "a", "Second", "t2"), 2),
        at(threaded("old", "archive", "Kept", "t3"), 3),
    ]
}

fn archive(key: &str) -> Intent {
    Intent::Archive {
        message: msg(ACCOUNT, key),
    }
}

/// The names of the rows of `folder`, which it opens first.
async fn listed_in(app: &App<FakeProvider>, host: &mut Host, folder: &str) -> Vec<String> {
    app.dispatch(open_folder(ACCOUNT, folder)).await;
    host.follow(app).await;
    host.names()
}

fn started(path: &Path, providers: Vec<FakeProvider>) -> App<FakeProvider> {
    let engine = Engine::open(path.join("mail.sqlite")).unwrap();
    let accounts = vec![account_with(ACCOUNT, providers)];
    feeding(engine, accounts, ListFeedMode::Drawn)
}

#[tokio::test(start_paused = true)]
async fn a_removal_made_offline_stays_off_its_folder_across_a_restart_and_a_folder_switch() {
    let rows = vec![RowRef::Message(msg(ACCOUNT, "m1"))];
    let moved = Intent::Folders(FolderIntent::MoveMessages {
        rows,
        folder: FolderRef::from_parts(ACCOUNT, "archive".to_owned()).unwrap(),
    });
    let deleted = Intent::Delete {
        message: msg(ACCOUNT, "m1"),
    };
    let thread = thread_ref(ACCOUNT, "t1");
    let archived = Intent::ArchiveThread { thread };
    for removal in [archive("m1"), archived, deleted, moved] {
        let dir = tempfile::tempdir().unwrap();
        let provider = FakeProvider::with_trash(mail());
        let down = provider.failure_switch();
        let app = started(dir.path(), vec![provider]);
        app.dispatch(Intent::RefreshMail).await;
        down.store(true, Ordering::SeqCst);
        let mut host = Host::default();
        assert_eq!(listed_in(&app, &mut host, "a").await, ["m2", "m1"]);

        app.dispatch(removal.clone()).await;
        host.follow(&app).await;
        assert_eq!(host.names(), ["m2"], "{removal:?}");
        assert_eq!(host.touched(), Some(1), "one row taken out");
        assert_eq!(listed_in(&app, &mut host, "archive").await, ["old"]);
        assert_eq!(listed_in(&app, &mut host, "a").await, ["m2"]);
        drop(app);

        let app = started(dir.path(), Vec::new());
        Box::pin(app.recover_outbox()).await;
        Box::pin(app.prime_snapshot()).await;
        let mut host = Host::default();
        host.follow(&app).await;
        assert_eq!(host.names(), ["m2"], "{removal:?}, in the unified inbox");
        assert_eq!(listed_in(&app, &mut host, "archive").await, ["old"]);
        assert_eq!(listed_in(&app, &mut host, "a").await, ["m2"]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_refused_removal_shows_the_row_again_before_any_sync() {
    let provider = FakeProvider::with_archive(mail());
    let (answers, down) = (provider.answers_to(), provider.failure_switch());
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    let mut host = Host::default();
    host.follow(&app).await;
    app.dispatch(archive("m1")).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["m2"], "it waits");

    // The server answers the queue and no sync gets through.
    let key = key("m1");
    answers.lock().unwrap().insert(key, EditAnswer::Refused);
    app.flush_outboxes().await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["m2", "m1"]);
    assert_eq!(host.touched(), Some(1), "one row put back");
}

#[tokio::test(start_paused = true)]
async fn a_lost_answer_keeps_the_row_away_until_a_sync_says_where_the_message_is() {
    for made in [true, false] {
        let provider = FakeProvider::with_archive(mail());
        let (answers, late) = (provider.answers_to(), provider.late_delivery());
        let (down, edits) = (provider.failure_switch(), provider.edits());
        let app = drawn(vec![account(ACCOUNT, provider)]);
        app.dispatch(Intent::RefreshMail).await;
        let mut host = Host::default();
        host.follow(&app).await;

        let key = key("m1");
        answers.lock().unwrap().insert(key, EditAnswer::Lost);
        // Its answer is lost and the server is away, so the sync that follows a write ends
        // without having looked.
        down.store(true, Ordering::SeqCst);
        app.dispatch(archive("m1")).await;
        host.follow(&app).await;
        assert_eq!(host.names(), ["m2"]);
        app.dispatch(Intent::RefreshMail).await;
        host.follow(&app).await;
        assert_eq!(host.names(), ["m2"], "a sync that failed says nothing");

        if made {
            let there = at(threaded("m1", "archive", "First", "t1"), 1);
            late.lock().unwrap().push(there);
        }
        down.store(false, Ordering::SeqCst);
        app.dispatch(Intent::RefreshMail).await;
        host.follow(&app).await;
        let (inbox, archived) = if made {
            (vec!["m2"], vec!["old", "m1"])
        } else {
            (vec!["m2", "m1"], vec!["old"])
        };
        assert_eq!(host.names(), inbox, "made: {made}");
        assert_eq!(listed_in(&app, &mut host, "archive").await, archived);
        assert!(edits.lock().unwrap().is_empty(), "never sent again");
    }
}

#[tokio::test(start_paused = true)]
async fn archiving_what_is_in_archive_hides_nothing() {
    let provider = FakeProvider::with_archive(mail());
    let down = provider.failure_switch();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    let mut host = Host::default();
    assert_eq!(listed_in(&app, &mut host, "archive").await, ["old"]);

    // It waits in the queue, and stays in the folder it is in.
    app.dispatch(archive("old")).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["old"]);
    assert_eq!(listed_in(&app, &mut host, "a").await, ["m2", "m1"]);
    assert_eq!(listed_in(&app, &mut host, "archive").await, ["old"]);
}

#[tokio::test(start_paused = true)]
async fn a_removal_in_one_account_leaves_the_same_key_in_the_other() {
    let provider = || FakeProvider::with_archive(mail());
    let first = provider();
    let down = first.failure_switch();
    let app = drawn(vec![account(ACCOUNT, first), account("acct-2", provider())]);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names(), ["m2", "m2", "m1", "m1"]);

    app.dispatch(archive("m1")).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["m2", "m2", "m1"]);
    let left = host.rows.as_ref().unwrap().last().unwrap();
    assert_eq!(mailcal_viewmodel::row_identity(left).0, "acct-2");
}

/// On a server where one message can be in several folders.
#[tokio::test(start_paused = true)]
async fn to_trash_takes_a_message_out_of_every_folder_and_out_of_trash_leaves_the_others() {
    let filed = |key: &str, folder: &str, minute| {
        let mut one = at(message(key, folder, "Filed twice"), minute);
        let archive = engine_core::ids::MailboxId::try_from("archive").unwrap();
        one.mailboxes.insert(archive);
        one
    };
    let provider = FakeProvider::with_trash(vec![filed("m1", "a", 1), filed("m2", "trash", 2)]);
    let down = provider.failure_switch();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    let mut host = Host::default();
    let moved = Intent::Delete {
        message: msg(ACCOUNT, "m1"),
    };
    let deleted = Intent::PermanentlyDelete {
        message: msg(ACCOUNT, "m2"),
    };
    for (folder, key, removal) in [("a", "m1", moved), ("trash", "m2", deleted)] {
        assert_eq!(listed_in(&app, &mut host, folder).await, [key]);
        app.dispatch(removal).await;
        host.follow(&app).await;
        assert_eq!(host.names(), [""; 0], "out of {folder}");
    }
    assert_eq!(listed_in(&app, &mut host, "archive").await, ["m2"]);
}

/// A conversation keeps its place by the messages left in it, and one hidden from the page is
/// made up for by the rows below it.
#[tokio::test(start_paused = true)]
async fn a_conversation_without_its_newest_message_moves_down_to_the_next() {
    let messages = vec![
        at(threaded("m1", "a", "One", "t1"), 1),
        at(threaded("m9", "a", "Re: One", "t1"), 9),
        at(message("m5", "a", "Two"), 5),
    ];
    let provider = FakeProvider::with_archive(messages);
    let down = provider.failure_switch();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names(), ["t1(2)", "m5"]);

    app.dispatch(archive("m9")).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["m5", "m1"]);
}

#[tokio::test(start_paused = true)]
async fn a_page_archived_whole_is_filled_from_below() {
    use crate::{BulkAction, PAGE};
    let one = |n: usize| {
        let (id, thread) = (format!("m{n}"), format!("t{n}"));
        at(threaded(&id, "a", "Subject", &thread), 1000 - n)
    };
    let provider = FakeProvider::with_archive((0..PAGE + 30).map(one).collect());
    let down = provider.failure_switch();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    down.store(true, Ordering::SeqCst);
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names().len(), PAGE);

    let rows = (0..PAGE).map(|n| RowRef::Message(msg(ACCOUNT, &format!("m{n}"))));
    app.dispatch(Intent::ActOnSelection {
        rows: rows.collect(),
        action: BulkAction::Archive,
    })
    .await;
    host.follow(&app).await;
    let below: Vec<String> = (PAGE..PAGE + 30).map(|n| format!("m{n}")).collect();
    assert_eq!(host.names(), below);
    assert!(!host.more);
}

#[tokio::test(start_paused = true)]
async fn a_conversation_that_moved_down_past_the_page_is_there_when_the_page_grows() {
    use crate::PAGE;
    let mut mail = vec![
        at(threaded("low", "a", "One", "t"), 1),
        at(threaded("top", "a", "Re: One", "t"), 1000),
    ];
    mail.extend((0..PAGE + 5).map(|n| at(message(&format!("m{n}"), "a", "Other"), 10 + n)));
    let provider = FakeProvider::with_archive(mail);
    let down = provider.failure_switch();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names()[0], "t(2)");

    down.store(true, Ordering::SeqCst);
    app.dispatch(archive("top")).await;
    host.follow(&app).await;
    assert_eq!(host.names().len(), PAGE);

    app.dispatch(Intent::ShowMore).await;
    host.follow(&app).await;
    assert_eq!(host.names().len(), PAGE + 6);
    assert_eq!(host.names().last().unwrap(), "low");
    assert!(!host.more);
}
