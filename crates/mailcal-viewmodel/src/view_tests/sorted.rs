//! A list in the order the person chose (`docs/list-view.md`): messages and conversations alike.

use mailcal_rules::list_view::{ListSort, ListSortDirection, ListSortKey};

use super::*;

fn sorted(messages: &[AccountMessage], mode: ViewMode, key: ListSortKey) -> MailboxListSnapshot {
    build_sorted(
        messages,
        &[],
        &[],
        vec![],
        (None, None),
        mode,
        ListSort::starting(key),
        ALL,
    )
}

fn from(id: &str, sender: &str, minute: u8, thread: Option<&str>) -> AccountMessage {
    at(
        "a",
        &with_from(
            message(id, id, minute, thread),
            Some(sender),
            "x@example.com",
        ),
    )
}

#[test]
fn a_flat_list_runs_by_sender_from_a() {
    let messages = vec![
        from("zoe", "Zoë", 50, None),
        from("emile", "Émile", 10, None),
        from("anna", "anna", 30, None),
    ];
    let snapshot = sorted(&messages, ViewMode::Flat, ListSortKey::From);
    assert_eq!(flat_subjects(&snapshot), vec!["anna", "emile", "zoe"]);
    assert_eq!(
        snapshot.list_view.sort,
        ListSort::starting(ListSortKey::From)
    );
}

#[test]
fn conversations_are_placed_by_the_message_their_row_shows() {
    // Each row shows its newest message: t2's from Bert, t1's from Yves. t1's older message from
    // Anna does not lift it above a row that reads Bert.
    let messages = vec![
        from("t1-new", "Yves", 40, Some("t1")),
        from("t1-old", "Anna", 5, Some("t1")),
        from("t2-new", "Bert", 50, Some("t2")),
        from("t2-old", "Zed", 45, Some("t2")),
    ];
    let snapshot = sorted(&messages, ViewMode::Threaded, ListSortKey::From);
    let ids: Vec<&str> = snapshot
        .rows
        .iter()
        .map(|row| match row {
            SnapshotRow::Thread(thread) => thread.thread_id.as_str(),
            SnapshotRow::Flat(_) => unreachable!(),
        })
        .collect();
    assert_eq!(ids, vec!["t2", "t1"]);
    // By date, oldest on top, a conversation is as recent as its latest message: t1's latest
    // (40) is older than t2's (50).
    let oldest_first = build_sorted(
        &messages,
        &[],
        &[],
        vec![],
        (None, None),
        ViewMode::Threaded,
        ListSort {
            key: ListSortKey::Date,
            direction: ListSortDirection::Ascending,
        },
        ALL,
    );
    let SnapshotRow::Thread(first) = &oldest_first.rows[0] else {
        panic!("expected a thread row");
    };
    assert_eq!(first.thread_id, "t1");
}

#[test]
fn an_out_of_scope_member_does_not_place_its_conversation() {
    // The owner's reply in Sent is from "Aaron" but out of scope, so it does not pull the
    // conversation to the top by sender.
    let mut messages = vec![
        from("t1-in", "Zed", 10, Some("t1")),
        from("t2-in", "Mia", 20, Some("t2")),
    ];
    messages.push(member(
        "a",
        &with_from(
            message("t1-sent", "t1-sent", 30, Some("t1")),
            Some("Aaron"),
            "me@example.com",
        ),
        true,
    ));
    let snapshot = sorted(&messages, ViewMode::Threaded, ListSortKey::From);
    let first = match &snapshot.rows[0] {
        SnapshotRow::Flat(row) => row.subject.clone(),
        SnapshotRow::Thread(thread) => thread.thread_id.clone(),
    };
    assert_eq!(first, "t2-in");
}
