//! The window a host opens on, and the changes that keep it true.

use engine_core::mail::Message;
use mailcal_viewmodel::{RowOp, ViewMode};

use super::{
    ListUpdate, Seen,
    host_fake::{Host, at, drawn, key, name},
};
use crate::{
    App, Intent, PAGE,
    tests_fakes::{FakeProvider, account, message, msg, open_folder, threaded},
};

const ACCOUNT: &str = "acct-1";

/// Three conversations of the Inbox, `t2` with an answer in Sent, and one message without any.
fn mail() -> Vec<Message> {
    vec![
        at(threaded("m1", "a", "One", "t1"), 1),
        at(threaded("m2", "a", "Two", "t2"), 2),
        at(threaded("s2", "sent", "Re: Two", "t2"), 9),
        at(threaded("m3", "a", "Three", "t3"), 3),
        at(message("m4", "a", "Four"), 4),
    ]
}

fn provider(messages: Vec<Message>) -> FakeProvider {
    FakeProvider::with_sent_and_archive(messages)
}

/// The rows of the snapshot every client draws today.
fn on_screen(app: &App<FakeProvider>) -> Vec<String> {
    app.mailbox_list().rows.iter().map(name).collect()
}

#[tokio::test(start_paused = true)]
async fn a_host_starts_with_the_window_and_is_then_told_of_changes() {
    let provider = provider(mail());
    let late = provider.late_delivery();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert!(matches!(host.told[..], [ListUpdate::Window(_)]));
    assert_eq!(host.names(), ["m4", "m3", "t2(2)", "m1"]);
    assert_eq!(host.names(), on_screen(&app));
    assert!(!host.more);

    // A new message on top of the list, and an answer that makes a conversation of a message:
    // another kind of row, so it is taken out and put in.
    late.lock().unwrap().extend([
        at(threaded("m5", "a", "Five", "t5"), 20),
        at(threaded("m6", "a", "Re: One", "t1"), 10),
    ]);
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["m5", "t1(2)", "m4", "m3", "t2(2)"]);
    assert_eq!(host.names(), on_screen(&app));
    assert_eq!(host.touched(), Some(3), "{:?}", host.told);
}

#[tokio::test(start_paused = true)]
async fn a_change_no_row_shows_wakes_nobody() {
    let app = drawn(vec![account(ACCOUNT, provider(mail()))]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;

    // The fake sends nothing new, and the pass writes its cursor.
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert_eq!(host.told, []);
}

#[tokio::test(start_paused = true)]
async fn a_flag_replaces_one_row_where_it_is() {
    let app = drawn(vec![account(ACCOUNT, provider(mail()))]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;

    app.dispatch(Intent::SetFlagged {
        message: msg(ACCOUNT, "m3"),
        flagged: true,
    })
    .await;
    host.follow(&app).await;
    let ops: Vec<&RowOp> = host
        .told
        .iter()
        .flat_map(|update| match update {
            ListUpdate::Changes(changes) => &changes.ops[..],
            other => panic!("a whole list for one flag: {other:?}"),
        })
        .collect();
    assert!(matches!(ops[..], [RowOp::Replace { at: 1, .. }]), "{ops:?}");
}

#[tokio::test(start_paused = true)]
async fn a_message_the_server_deleted_leaves_its_conversation_and_the_last_one_leaves_the_list() {
    let mut messages = mail();
    messages.push(at(threaded("m5", "a", "Re: Two", "t2"), 5));
    let provider = provider(messages);
    let deleted = provider.late_deletions();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names(), ["t2(3)", "m4", "m3", "m1"]);

    deleted.lock().unwrap().push(key("m5"));
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    // It stands at its older message now, below the rows it stood above.
    assert_eq!(host.names(), ["m4", "m3", "t2(2)", "m1"]);

    // Only the answer in Sent is left, which the Inbox does not list by itself.
    deleted.lock().unwrap().push(key("m2"));
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["m4", "m3", "m1"]);
    assert_eq!(host.touched(), Some(1));
}

#[tokio::test(start_paused = true)]
async fn a_host_with_another_window_than_the_last_is_given_everything() {
    let provider = provider(mail());
    let late = provider.late_delivery();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    let first = host.seen;

    let arrival = at(threaded("m5", "a", "Five", "t5"), 20);
    late.lock().unwrap().push(arrival);
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert!(host.seen.list > first.list);

    // The update never reached this one, or was applied to something else.
    for seen in [first, Seen::default()] {
        let update = app.list_feed_next(seen).await.unwrap();
        let Some(ListUpdate::Window(window)) = update.list else {
            panic!("not the whole list: {:?}", update.list);
        };
        assert_eq!(Some(window.revision), host.seen.list);
        assert_eq!(window.rows.len(), 5);
    }
}

/// `count` messages, the last the newest.
fn many(count: usize) -> Vec<Message> {
    let one = |n: usize| {
        let (id, thread) = (format!("m{n:04}"), format!("t{n}"));
        // Three a minute: the later key first within one.
        at(threaded(&id, "a", "Subject", &thread), n / 3)
    };
    (0..count).map(one).collect()
}

#[tokio::test(start_paused = true)]
async fn more_rows_follow_the_page_and_an_old_conversation_waits_for_its_own() {
    for mode in [ViewMode::Threaded, ViewMode::Flat] {
        let app = drawn(vec![account(ACCOUNT, provider(many(PAGE * 2 + 20)))]);
        app.dispatch(Intent::SetViewMode(mode)).await;
        app.dispatch(Intent::RefreshMail).await;
        let mut host = Host::default();
        host.follow(&app).await;
        assert_eq!(host.names().len(), PAGE);
        assert!(host.more);

        // Far below the page: it changed, and the list does not grow a row out of its place.
        app.dispatch(Intent::SetFlagged {
            message: msg(ACCOUNT, "m0003"),
            flagged: true,
        })
        .await;
        host.follow(&app).await;
        assert_eq!(host.told, []);

        app.dispatch(Intent::ShowMore).await;
        host.follow(&app).await;
        assert_eq!(
            host.touched(),
            Some(PAGE),
            "the rows below, and those alone"
        );
        app.dispatch(Intent::ShowMore).await;
        host.follow(&app).await;
        assert!(!host.more);
        let all: Vec<String> = (0..PAGE * 2 + 20)
            .rev()
            .map(|n| format!("m{n:04}"))
            .collect();
        assert_eq!(host.names(), all, "none skipped, none twice");
    }
}

fn id(message: &Message) -> String {
    message.id.key().as_str().to_owned()
}

/// `count` new conversations, all newer than those of [`many`].
fn arrivals(count: usize) -> Vec<Message> {
    let one = |n: usize| {
        let (id, thread) = (format!("n{n:04}"), format!("late{n}"));
        at(threaded(&id, "a", "Subject", &thread), 1000 + n)
    };
    (0..count).map(one).collect()
}

#[tokio::test(start_paused = true)]
async fn arrivals_push_the_oldest_rows_off_the_page_and_the_next_page_brings_them_back() {
    let provider = provider(many(PAGE * 2 + 20));
    let late = provider.late_delivery();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;

    late.lock().unwrap().extend(arrivals(PAGE));
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    let mut all: Vec<String> = arrivals(PAGE).iter().map(id).rev().collect();
    all.extend(many(PAGE * 2 + 20).iter().map(id).rev());
    assert_eq!(host.names(), all[..PAGE]);
    assert!(host.more);

    let before = host.seen;
    app.dispatch(Intent::ShowMore).await;
    host.follow(&app).await;
    assert!(host.seen.list > before.list);
    assert_eq!(host.touched(), Some(PAGE), "a full page, and that alone");
    assert_eq!(host.names(), all[..PAGE * 2]);
}

#[tokio::test(start_paused = true)]
async fn a_first_sync_never_fills_the_window_past_what_was_asked_for() {
    let provider = provider(Vec::new());
    let late = provider.late_delivery();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert!(!host.more);

    let mut mail = many(PAGE * 2 + 50);
    let all: Vec<String> = mail.iter().map(id).rev().collect();
    while !mail.is_empty() {
        let commit = mail.split_off(mail.len() - 50);
        late.lock().unwrap().extend(commit);
        app.dispatch(Intent::RefreshMail).await;
        host.follow(&app).await;
        assert!(host.names().len() <= PAGE);
    }
    assert!(host.more);
    while host.more {
        app.dispatch(Intent::ShowMore).await;
        host.follow(&app).await;
    }
    assert_eq!(host.names(), all);
}

#[tokio::test(start_paused = true)]
async fn asking_for_more_is_answered_when_nothing_follows() {
    let app = drawn(vec![account(ACCOUNT, provider(mail()))]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    let before = host.seen;
    app.dispatch(Intent::ShowMore).await;
    host.follow(&app).await;
    assert!(host.seen.list > before.list);
    assert_eq!(host.touched(), Some(0));
    assert_eq!(host.told.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_is_tried_again_though_nothing_else_happens() {
    let provider = provider(mail());
    let late = provider.late_delivery();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;

    let arrival = at(threaded("m5", "a", "Five", "t5"), 20);
    late.lock().unwrap().push(arrival);
    app.dispatch(Intent::RefreshMail).await;
    // Once for the change, and once for the word it left behind.
    app.list_feed.fail_reads(2);
    host.follow(&app).await;
    assert_eq!(host.names(), ["m5", "m4", "m3", "t2(2)", "m1"]);
}

#[tokio::test(start_paused = true)]
async fn a_change_too_large_to_name_is_read_as_a_page() {
    let app = drawn(vec![account(ACCOUNT, provider(Vec::new()))]);
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names(), Vec::<String>::new());

    let app = drawn(vec![account(ACCOUNT, provider(many(2500)))]);
    let mut host = Host::default();
    host.follow(&app).await;
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert_eq!(host.names().len(), PAGE);
    assert_eq!(host.names()[0], "m2499");
}

#[tokio::test(start_paused = true)]
async fn another_folder_is_another_window_and_a_search_is_drawn_elsewhere() {
    let app = drawn(vec![account(ACCOUNT, provider(mail()))]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;

    app.dispatch(open_folder(ACCOUNT, "sent")).await;
    host.follow(&app).await;
    assert!(matches!(host.told[..], [ListUpdate::Window(_)]));
    assert_eq!(host.names(), ["t2(2)"]);

    app.dispatch(Intent::Search(Some("Three".to_owned()))).await;
    host.follow(&app).await;
    assert!(matches!(host.told[..], [ListUpdate::Elsewhere { .. }]));
    assert_eq!(host.rows, None);

    app.dispatch(Intent::Search(None)).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["t2(2)"]);
}

#[tokio::test(start_paused = true)]
async fn the_unified_inbox_is_one_list_of_every_account() {
    let other = vec![
        at(threaded("m1", "a", "Uno", "t1"), 2),
        at(threaded("m9", "a", "Nueve", "t9"), 30),
    ];
    let late_account = provider(other);
    let deleted = late_account.late_deletions();
    let app = drawn(vec![
        account(ACCOUNT, provider(mail())),
        account("acct-2", late_account),
    ]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.names(), ["m9", "m4", "m3", "m1", "t2(2)", "m1"]);

    // One key names a message in each account; the other account's stays.
    deleted.lock().unwrap().push(key("m1"));
    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    assert_eq!(host.names(), ["m9", "m4", "m3", "t2(2)", "m1"]);
}

#[tokio::test(start_paused = true)]
async fn the_pane_is_the_snapshots_and_moves_with_a_folder_and_with_a_tree() {
    let mut inbox = FakeProvider::with_unread(mail(), 545);
    inbox = inbox.bound_to("a");
    let app = drawn(vec![account(ACCOUNT, inbox)]);
    let mut host = Host::default();
    host.follow(&app).await;
    assert_eq!(host.pane.unified_unread, 0);

    app.dispatch(Intent::RefreshMail).await;
    host.follow(&app).await;
    // The server's count, whatever this device holds of the folder.
    assert_eq!(host.pane.unified_unread, 545);
    let snapshot = app.mailbox_list();
    assert_eq!(host.pane.account_folders, snapshot.account_folders);
    assert_eq!(host.pane.accounts, snapshot.accounts);

    let (before, account) = (host.seen, ACCOUNT.to_owned());
    let expanded = !host.pane.accounts[0].expanded;
    app.dispatch(Intent::SetAccountExpanded { account, expanded })
        .await;
    host.follow(&app).await;
    assert_eq!(host.pane.accounts[0].expanded, expanded);
    assert!(host.seen.pane > before.pane);
    assert_eq!(host.told, [], "the list is as it was");
}

#[tokio::test(start_paused = true)]
async fn a_host_that_stops_waiting_loses_nothing() {
    let provider = provider(mail());
    let late = provider.late_delivery();
    let app = drawn(vec![account(ACCOUNT, provider)]);
    app.dispatch(Intent::RefreshMail).await;
    let mut host = Host::default();
    host.follow(&app).await;

    let arrival = at(threaded("m5", "a", "Five", "t5"), 20);
    late.lock().unwrap().push(arrival);
    app.dispatch(Intent::RefreshMail).await;
    // Dropped at each point where it waits, from the first on.
    for polls in 1..12 {
        let mut next = Box::pin(app.list_feed_next(host.seen));
        for _ in 0..polls {
            if futures::poll!(&mut next).is_ready() {
                // Handed out and lost on the way: the next answer is the whole list.
                break;
            }
            tokio::task::yield_now().await;
        }
    }
    host.follow(&app).await;
    assert_eq!(host.names(), ["m5", "m4", "m3", "t2(2)", "m1"]);
}

#[tokio::test]
async fn a_feed_nobody_draws_from_answers_at_once_and_reads_nothing() {
    use super::{ListFeedMode, host_fake::feeding};
    for mode in [ListFeedMode::Off, ListFeedMode::Shadow] {
        let engine = engine_api::Engine::open_in_memory().unwrap();
        let app = feeding(engine, vec![account(ACCOUNT, provider(mail()))], mode);
        assert_eq!(app.list_feed_next(Seen::default()).await, None);
        assert!(app.list_feed.out().current().is_none());
    }
}
