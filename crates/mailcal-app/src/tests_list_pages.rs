//! Scrolling down a long folder reads the rows under the ones already held, not the folder's top
//! again, and shows every message once in its order.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_api::{AccountId, MailListRow, ProviderKey};
use engine_core::{mail::Message, time::UtcDateTime};
use mailcal_rules::SnapshotRow;
use mailcal_viewmodel::{MailboxListSnapshot, ViewMode};

use crate::{
    App, Intent, MIN_LOAD_WINDOW, WINDOW_BUCKET,
    tests_fakes::{FakeProvider, account, app, open_folder, threaded},
};

/// A message in `mailbox` on `thread`, `minutes` older than the newest there can be.
fn aged(key: &str, mailbox: &str, thread: &str, minutes: usize) -> Message {
    let mut message = threaded(key, mailbox, "Subject", thread);
    let newest = UtcDateTime::new(2026, 6, 28, 12, 0, 0).expect("a valid instant");
    let age = Duration::from_secs(60 * u64::try_from(minutes).expect("a small age"));
    message.received_at = Some(newest.checked_sub(age).expect("a valid instant"));
    message
}

/// `count` messages of folder `a`, newest first from ten minutes on, each its own conversation.
fn folder(count: usize) -> Vec<Message> {
    (0..count)
        .map(|index| {
            let key = format!("m{index:05}");
            aged(&key, "a", &key, index + 10)
        })
        .collect()
}

async fn opened(provider: FakeProvider, mode: ViewMode) -> App<FakeProvider> {
    let app = app(
        vec![account("acct-1", provider)],
        &Arc::new(Mutex::new(Vec::new())),
    );
    // The messages carry fixed dates, which a bounded depth would come to leave out.
    app.set_account_sync_depth("acct-1", 0).await;
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(mode)).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    app
}

/// The rows held of the list on screen, and the other messages of their conversations.
fn held(app: &App<FakeProvider>) -> (Vec<Arc<MailListRow>>, Vec<Arc<MailListRow>>) {
    let cache = app.row_cache.lock().unwrap();
    let cached = cache.as_ref().expect("the list is held");
    (cached.rows.to_vec(), cached.members.to_vec())
}

/// How many of `before` are still the very rows that were read then: one read again is another.
fn still_held(before: &[Arc<MailListRow>], after: &[Arc<MailListRow>]) -> usize {
    let same = |(old, new): &(&Arc<MailListRow>, &Arc<MailListRow>)| Arc::ptr_eq(old, new);
    before.iter().zip(after).filter(same).count()
}

/// The keys the list shows, as messages or by the newest message of each conversation.
fn keys(list: &MailboxListSnapshot) -> Vec<String> {
    list.rows
        .iter()
        .map(|row| match row {
            SnapshotRow::Flat(row) => row.key.clone(),
            SnapshotRow::Thread(row) => row.latest_key.clone(),
        })
        .collect()
}

/// The first place where two lists of keys part, without printing thousands of them.
fn parting(shown: &[String], expected: &[String]) -> Option<(usize, Option<String>)> {
    let at = shown.iter().zip(expected).position(|(a, b)| a != b);
    let at =
        at.or_else(|| (shown.len() != expected.len()).then(|| shown.len().min(expected.len())));
    at.map(|at| (at, shown.get(at).cloned()))
}

async fn scroll_to_the_end(app: &App<FakeProvider>) {
    while app.mailbox_list().rows.len() < app.mailbox_list().total {
        let before = app.mailbox_list().rows.len();
        app.dispatch(Intent::ShowMore).await;
        assert!(app.mailbox_list().rows.len() > before, "stuck at {before}");
    }
}

#[tokio::test]
async fn each_step_down_a_long_folder_reads_only_the_rows_under_the_ones_held() {
    for mode in [ViewMode::Flat, ViewMode::Threaded] {
        let app = opened(FakeProvider::with(folder(5_000)), mode).await;
        assert_eq!(held(&app).0.len(), MIN_LOAD_WINDOW, "the first screen");

        while app.mailbox_list().rows.len() < 5_000 {
            let (before, _) = held(&app);
            app.dispatch(Intent::ShowMore).await;
            let (after, _) = held(&app);
            assert_eq!(still_held(&before, &after), before.len(), "none read again");
            assert!(after.len() - before.len() <= WINDOW_BUCKET, "one page more");
        }

        let expected: Vec<String> = (0..5_000).map(|index| format!("m{index:05}")).collect();
        assert_eq!(parting(&keys(&app.mailbox_list()), &expected), None);
    }
}

#[tokio::test]
async fn mail_arriving_between_two_pages_repeats_and_skips_nothing() {
    let provider = FakeProvider::with(folder(3_000));
    let late = provider.late_delivery();
    let app = opened(provider, ViewMode::Flat).await;
    app.dispatch(Intent::ShowMore).await;
    late.lock().unwrap().extend((0..7).map(|index| {
        let key = format!("new{index}");
        aged(&key, "a", &key, index)
    }));

    app.dispatch(Intent::RefreshMail).await;
    scroll_to_the_end(&app).await;

    let shown = keys(&app.mailbox_list());
    assert_eq!(shown.len(), 3_007);
    assert_eq!(shown.iter().collect::<HashSet<_>>().len(), 3_007);
    assert_eq!((shown[0].as_str(), shown[7].as_str()), ("new0", "m00000"));
}

/// A flag change on a message far down the folder streams in while the list is one short: the
/// row then stands at the end of the held rows with thousands missing above it.
#[tokio::test]
async fn an_older_message_spliced_in_live_is_not_where_the_next_page_starts() {
    let messages = folder(3_000);
    let app = opened(FakeProvider::with(messages.clone()), ViewMode::Flat).await;
    let id = AccountId::try_from("acct-1").unwrap();
    let gone = ProviderKey::new("m00003").unwrap();
    app.apply_live_mail_delta(&id, &[], &[gone], 0);
    app.apply_live_mail_delta(&id, &messages[2_900..2_901], &[], 0);
    let (rows, _) = held(&app);
    assert_eq!(rows.last().unwrap().mail.key.as_str(), "m02900");

    scroll_to_the_end(&app).await;

    let expected: Vec<String> = (0..3_000).map(|index| format!("m{index:05}")).collect();
    assert_eq!(parting(&keys(&app.mailbox_list()), &expected), None);
}

#[tokio::test]
async fn a_conversation_on_both_sides_of_a_page_is_one_row() {
    let mut messages = folder(3_000);
    // Two of the conversation in the first page, two under it, and the owner's reply elsewhere.
    for index in [100, 499, 500, 1_900] {
        messages[index] = aged(&format!("m{index:05}"), "a", "long", index + 10);
    }
    messages.push(aged("reply", "sent", "long", 5_000));
    let app = opened(
        FakeProvider::with_sent_and_archive(messages),
        ViewMode::Threaded,
    )
    .await;
    let conversation = |list: &MailboxListSnapshot| -> Vec<u32> {
        let rows = list.rows.iter().filter_map(|row| match row {
            SnapshotRow::Thread(row) if row.message_count > 1 => Some(row.message_count),
            _ => None,
        });
        rows.collect()
    };
    app.dispatch(Intent::ShowMore).await;
    assert!(held(&app).0.len() > MIN_LOAD_WINDOW, "the second page");
    assert_eq!(conversation(&app.mailbox_list()), [5]);
    let members: Vec<_> = held(&app).1;
    assert_eq!(members.len(), 1, "a row is not also a member: {members:?}");

    scroll_to_the_end(&app).await;

    let list = app.mailbox_list();
    assert_eq!(conversation(&list), [5]);
    assert_eq!(list.rows.len(), 2_997);
}

#[tokio::test]
async fn the_unified_inbox_continues_over_two_accounts() {
    let every_other = |start: usize| -> Vec<Message> {
        let ages = (start..3_000).step_by(2);
        ages.map(|age| aged(&format!("m{age:05}"), "a", &format!("t{age}"), age))
            .collect()
    };
    let app = app(
        vec![
            account("acct-1", FakeProvider::with(every_other(0))),
            account("acct-2", FakeProvider::with(every_other(1))),
        ],
        &Arc::new(Mutex::new(Vec::new())),
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(Intent::SelectAccount(None)).await;
    let (first, _) = held(&app);
    assert_eq!(first.len(), MIN_LOAD_WINDOW, "both accounts together");

    app.dispatch(Intent::ShowMore).await;
    let (second, _) = held(&app);
    assert_eq!(still_held(&first, &second), first.len());
    scroll_to_the_end(&app).await;

    let expected: Vec<String> = (0..3_000).map(|age| format!("m{age:05}")).collect();
    assert_eq!(parting(&keys(&app.mailbox_list()), &expected), None);
}
