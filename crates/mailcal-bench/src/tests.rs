//! The mailbox is the same everywhere, and each cell measures what it says.

use std::collections::{HashMap, HashSet};

use engine_api::Message;

use crate::{
    cells::{Cell, PAGE, Run, restore, run},
    change::Change,
    mailbox::{INBOX, Today, conversations, folder_id, messages},
    shape::Shape,
    store::seed_shape,
};

/// Today, because the app drops what a sync brings from before the months it keeps.
fn day() -> String {
    time::OffsetDateTime::now_utc().date().to_string()
}

/// Enough mail for more than six pages of conversations.
const SMALL: Shape = Shape::inbox_of(2_013);

fn today() -> Today {
    Today::of(&day()).expect("a day")
}

fn in_inbox(message: &Message) -> bool {
    message.mailboxes.iter().any(|id| *id == folder_id(INBOX))
}

#[test]
fn a_shape_holds_what_its_name_says_and_every_key_once() {
    for (name, folders) in [("2013", 0), ("deep", 60 * 30)] {
        let all = messages(Shape::named(name).expect("a shape"), today());
        let inbox = all.iter().filter(|m| in_inbox(m)).count();
        assert_eq!(inbox, 2_013 + folders, "{name}");
        let keys: HashSet<_> = all.iter().map(|m| m.id.key().as_str()).collect();
        assert_eq!(keys.len(), all.len(), "{name}");
    }
}

#[test]
fn no_message_is_outside_the_three_months_an_account_keeps() {
    let all = messages(SMALL, today());
    let oldest = all.iter().filter_map(|m| m.received_at).min();
    assert!(oldest >= Some(today().less(u64::MAX)));
    assert!(today().less(u64::MAX) > today_less_days(89));
}

fn today_less_days(days: u64) -> engine_api::UtcDateTime {
    engine_api::UtcDateTime::parse_rfc3339(&format!("{}T00:00:00Z", day()))
        .expect("a date")
        .checked_sub(std::time::Duration::from_secs(days * 86_400))
        .expect("a date")
}

#[test]
fn the_deep_mailbox_has_its_long_conversations_on_top() {
    let mut all = messages(Shape::named("deep").expect("a shape"), today());
    all.sort_by_key(|m| std::cmp::Reverse(m.received_at));
    let mut sizes: HashMap<&str, usize> = HashMap::new();
    for message in &all[..60 * 30] {
        *sizes
            .entry(message.thread.as_ref().expect("a thread").id.as_str())
            .or_default() += 1;
    }
    assert_eq!(sizes.len(), 60);
    assert!(sizes.values().all(|size| *size == 30));
}

#[test]
fn a_change_is_the_same_whether_or_not_the_whole_mailbox_is_built() {
    let whole = conversations(SMALL, SMALL.inbox, today());
    let start = conversations(SMALL, 500, today());
    // The last conversation of a shorter mailbox may be cut off.
    let same = start.len() - 100;
    assert_eq!(whole[..same], start[..same]);
    assert_eq!(Change::of(SMALL, today()), Change::of(SMALL, today()));
}

async fn go(dir: &std::path::Path, cell: Cell, change: &Change) -> Run {
    let run = run(dir, cell, || Ok(change.clone())).await;
    run.unwrap_or_else(|failure| panic!("{cell:?}: {failure}"))
}

/// One store for all of it: seeding is the slow part.
#[tokio::test(flavor = "multi_thread")]
async fn every_cell_waits_for_what_it_names_and_a_restore_undoes_the_change() {
    let dir = tempfile::tempdir().expect("a directory");
    let dir = dir.path();
    let seeded = seed_shape(dir, "small", SMALL, true, &day())
        .await
        .expect("a seeded store");
    assert_eq!(seeded.inbox, 2_013);
    let change = Change::of(SMALL, today());
    assert_eq!(change.changed.len(), 8, "every changed message was found");

    let launch = go(dir, Cell::Launch, &change).await;
    assert_eq!((launch.rows, launch.server_calls), (100, 0));
    assert_eq!(launch.first_rows, Some(PAGE));

    let opened = go(dir, Cell::Open, &change).await;
    assert_eq!((opened.rows, opened.server_calls), (100, 0));
    assert!(opened.first_us <= opened.settled_us);

    let paged = go(dir, Cell::Page(1), &change).await;
    assert_eq!((paged.rows, paged.first_rows), (200, Some(200)));
    assert_eq!(go(dir, Cell::Page(4), &change).await.rows, 500);
    assert_eq!(go(dir, Cell::Page(5), &change).await.rows, 600);

    let landed = go(dir, Cell::Land, &change).await;
    assert!(landed.first_us < landed.settled_us, "the bodies come after");
    // The folder list, the mail, and one source for each message that arrived.
    assert_eq!(landed.server_calls, 2 + change.arrived.len());
    let again = go(dir, Cell::Open, &change).await;
    assert_ne!(
        again.digest, opened.digest,
        "the change stayed in the store"
    );
    restore(dir, &change).await.expect("a restore");
    assert_eq!(go(dir, Cell::Open, &change).await.digest, opened.digest);

    let reached = go(dir, Cell::ReachAll, &change).await;
    assert!(reached.rows > 600);
    assert!(reached.rows <= seeded.inbox_conversations);
    let client = go(dir, Cell::ReachClient, &change).await;
    assert!(client.rows <= reached.rows);
}

/// Long conversations fill the window the app reads, so its first list is short of rows, and a
/// client that pages while the list says there is more still reaches every conversation.
#[tokio::test(flavor = "multi_thread")]
async fn every_cell_answers_over_long_conversations() {
    let dir = tempfile::tempdir().expect("a directory");
    let dir = dir.path();
    let shape = Shape::named("deep").expect("a shape");
    let seeded = seed_shape(dir, "deep", shape, true, &day())
        .await
        .expect("a seeded store");
    let change = Change::of(shape, today());
    for (name, cell) in Cell::ALL {
        let run = go(dir, cell, &change).await;
        assert!(run.rows > 0, "{name}");
        assert!(run.rows <= seeded.inbox_conversations + 5, "{name}");
        assert_eq!(run.first_rows.is_some(), run.first_us.is_some(), "{name}");
        assert_eq!(
            run.first_rows.is_some(),
            run.first_digest.is_some(),
            "{name}"
        );
        if cell != Cell::Land {
            assert_eq!(run.first_digest, run.settled_top_digest, "{name}");
        }
        if let Cell::Page(_) = cell
            && run.first_rows.is_none()
        {
            assert!(run.settled_us.is_some(), "{name}");
        }
        if cell == Cell::ReachAll {
            let held = go(dir, Cell::Page(5), &change).await;
            assert!(run.rows >= held.rows, "{} of {}", run.rows, held.rows);
            assert!(run.steps > Some(5));
            assert_eq!(run.rows, seeded.inbox_conversations, "{name}");
        }
        if cell == Cell::ReachClient {
            assert_eq!(run.rows, seeded.inbox_conversations, "{name}");
        }
        if cell == Cell::Land {
            restore(dir, &change).await.expect("a restore");
        }
    }
}
