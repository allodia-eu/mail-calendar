//! A folder whose newest mail is a few long conversations: the messages one load reads make few
//! rows, and the list still says there is more and still reaches the folder's end.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_core::{mail::Message, time::UtcDateTime};
use mailcal_rules::{ListFilter, SnapshotRow};
use mailcal_viewmodel::{MailboxListSnapshot, ViewMode};

use crate::{
    App, Intent, MIN_LOAD_WINDOW,
    tests_fakes::{FakeProvider, account, app, open_folder, threaded},
};

/// Message `index` of the folder, counted from the newest, on `thread`.
fn nth(index: usize, thread: &str) -> Message {
    let mut message = threaded(&format!("m{index:05}"), "a", "Subject", thread);
    let newest = UtcDateTime::new(2026, 6, 28, 12, 0, 0).expect("a valid instant");
    let age = Duration::from_secs(60 * u64::try_from(index).expect("a small index"));
    message.received_at = Some(newest.checked_sub(age).expect("a valid instant"));
    message
}

/// `sizes` conversations of that many messages each, the first one newest.
pub(super) fn conversations(sizes: &[usize]) -> Vec<Message> {
    let threads = sizes
        .iter()
        .enumerate()
        .flat_map(|(thread, size)| std::iter::repeat_n(thread, *size));
    threads
        .enumerate()
        .map(|(index, thread)| nth(index, &format!("t{thread}")))
        .collect()
}

/// The folder open in the threaded view over `messages`.
pub(super) async fn opened(messages: Vec<Message>) -> App<FakeProvider> {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(messages))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Threaded)).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    app
}

pub(super) fn has_more(list: &MailboxListSnapshot) -> bool {
    list.rows.len() < list.total
}

/// Pages as a client does, while the list says there is more, and returns the rows after each
/// step. Every step has to add a row or end the list: a client that got neither has nothing new
/// to scroll to, and does not ask again.
async fn page_to_the_end(app: &App<FakeProvider>) -> Vec<usize> {
    let mut reached = vec![app.mailbox_list().rows.len()];
    while has_more(&app.mailbox_list()) {
        app.dispatch(Intent::ShowMore).await;
        let list = app.mailbox_list();
        assert!(
            list.rows.len() > *reached.last().unwrap() || !has_more(&list),
            "a step added no row and did not end the list: {reached:?} of {}",
            list.total,
        );
        reached.push(list.rows.len());
    }
    reached
}

#[tokio::test]
async fn a_full_load_of_long_conversations_says_there_is_more() {
    let mut sizes = vec![30; 60];
    sizes.extend([1; 300]);
    let app = opened(conversations(&sizes)).await;

    let first = app.mailbox_list();
    assert_eq!(
        first.rows.len(),
        MIN_LOAD_WINDOW.div_ceil(30),
        "the conversations the first load touches",
    );
    assert!(has_more(&first), "{} of {}", first.rows.len(), first.total);
}

#[tokio::test]
async fn paging_past_long_conversations_reaches_every_one() {
    let mut sizes = vec![30; 140];
    sizes.extend([1; 300]);
    let app = opened(conversations(&sizes)).await;

    let reached = page_to_the_end(&app).await;

    assert_eq!(reached.last(), Some(&sizes.len()), "{reached:?}");
    let end = app.mailbox_list();
    assert_eq!(end.total, sizes.len(), "the end is the end");
    assert!(
        matches!(&end.rows[0], SnapshotRow::Thread(row) if row.message_count == 30),
        "a conversation is whole",
    );
}

#[tokio::test]
async fn a_rebuild_keeps_as_far_as_the_list_was_read() {
    let mut sizes = vec![30; 140];
    sizes.extend([1; 300]);
    let app = opened(conversations(&sizes)).await;
    page_to_the_end(&app).await;

    app.dispatch(Intent::RefreshMail).await;

    let list = app.mailbox_list();
    assert_eq!((list.rows.len(), list.total), (sizes.len(), sizes.len()));

    app.dispatch(open_folder("acct-1", "a")).await;
    assert!(
        app.mailbox_list().rows.len() < sizes.len(),
        "opening the folder starts at the top again"
    );
}

#[tokio::test]
async fn one_conversation_longer_than_the_load_does_not_hide_what_is_under_it() {
    let app = opened(conversations(&[2_600, 1, 1])).await;
    assert_eq!(app.mailbox_list().rows.len(), 1);
    assert!(has_more(&app.mailbox_list()));

    assert_eq!(page_to_the_end(&app).await, [1, 3]);
}

#[tokio::test]
async fn a_list_whose_whole_first_load_was_just_archived_shows_what_is_under_it() {
    let app = opened(conversations(&[1; 700])).await;
    let account = engine_api::AccountId::try_from("acct-1").unwrap();
    let gone: Vec<_> = (0..MIN_LOAD_WINDOW)
        .map(|index| engine_api::ProviderKey::new(format!("m{index:05}")).unwrap())
        .collect();
    app.hide_rows(&account, &gone).await;

    app.dispatch(open_folder("acct-1", "a")).await;

    let list = app.mailbox_list();
    assert_eq!(list.empty_reason, None);
    assert!(!list.rows.is_empty(), "of {}", list.total);
}

#[tokio::test]
async fn a_live_arrival_leaves_the_list_saying_there_is_more() {
    let app = opened(conversations(&[30; 60])).await;
    let account = engine_api::AccountId::try_from("acct-1").unwrap();
    let mut fresh = nth(0, "fresh");
    fresh.id = engine_core::ids::MessageId::try_from("fresh").unwrap();

    app.apply_live_mail_delta(&account, &[fresh], &[], 0);

    let list = app.mailbox_list();
    assert_eq!(list.rows.len(), MIN_LOAD_WINDOW.div_ceil(30) + 1);
    assert!(has_more(&list), "of {}", list.total);
}

/// A load that reads exactly all there is cannot tell that it has: the step after it can.
#[tokio::test]
async fn a_folder_of_exactly_one_load_ends_where_it_ends() {
    let app = opened(conversations(&[1; MIN_LOAD_WINDOW])).await;
    let first = app.mailbox_list();
    assert!(has_more(&first) && !first.total_is_exact);

    page_to_the_end(&app).await;
    let end = app.mailbox_list();
    assert_eq!(
        (end.rows.len(), end.total, end.total_is_exact),
        (MIN_LOAD_WINDOW, MIN_LOAD_WINDOW, true)
    );

    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    let flat = app.mailbox_list();
    assert_eq!((flat.total, flat.total_is_exact), (MIN_LOAD_WINDOW, true));
    page_to_the_end(&app).await;
    assert_eq!(app.mailbox_list().rows.len(), MIN_LOAD_WINDOW);
}

#[tokio::test]
async fn a_filtered_list_reads_past_a_long_conversation() {
    let app = opened(conversations(&[2_600, 1, 1])).await;
    app.dispatch(Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;
    let first = app.mailbox_list();
    assert_eq!(first.list_view.filter, Some(ListFilter::Unread));
    assert!(has_more(&first));

    assert_eq!(page_to_the_end(&app).await, [1, 3]);
}

/// Each step reads on from the depth the last one reached, twice as far, however short the pages
/// it makes are.
#[tokio::test]
async fn a_step_starts_at_the_depth_the_last_one_reached() {
    let app = opened(conversations(&[2_600, 2_600, 1])).await;
    assert_eq!(app.load_window(), MIN_LOAD_WINDOW);
    app.dispatch(Intent::ShowMore).await;
    assert_eq!(app.mailbox_list().rows.len(), 2);
    let reached = app.load_window();

    app.dispatch(Intent::ShowMore).await;

    assert_eq!(app.mailbox_list().rows.len(), 3);
    assert_eq!(app.load_window(), 2 * reached);
}
