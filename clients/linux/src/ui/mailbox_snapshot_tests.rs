//! The rows and the pane the list feed brings, over the snapshot the core publishes.

use mailcal_bindings::{
    AccountRow, Intent, ListFeedPane, ListFeedUpdate, ListOp, ListUpdate, MailboxListSnapshot,
    SnapshotRow,
};

use super::HeldSnapshot;
use crate::ui::{
    mailbox::thread_tests::{flat, snapshot},
    model::empty_mailbox,
    selection::{SelectMode, Selection},
};

fn row(name: &str) -> SnapshotRow {
    flat(name, "a@example.test", false)
}

fn rows(names: &str) -> Vec<SnapshotRow> {
    names.split_whitespace().map(row).collect()
}

fn names(held: &HeldSnapshot) -> String {
    let names: Vec<&str> = held
        .rows
        .iter()
        .map(|row| match row {
            SnapshotRow::Flat { row } => row.key.as_str(),
            SnapshotRow::Thread { row } => row.thread_id.as_str(),
        })
        .collect();
    names.join(" ")
}

fn update(list: ListUpdate, more: bool) -> ListFeedUpdate {
    ListFeedUpdate {
        list: Some(list),
        more,
        pane: None,
    }
}

fn window(revision: u64, names: &str) -> ListFeedUpdate {
    let rows = rows(names);
    update(ListUpdate::Window { revision, rows }, false)
}

fn changes(base: u64, revision: u64, ops: Vec<ListOp>) -> ListFeedUpdate {
    update(
        ListUpdate::Changes {
            base,
            revision,
            ops,
        },
        false,
    )
}

/// A list the core published, then the feed's window over it.
fn fed(names: &str) -> HeldSnapshot {
    let mut held = HeldSnapshot::new(snapshot(rows("published")));
    held.take_in(window(1, names));
    held
}

#[test]
fn a_window_takes_the_place_of_every_row() {
    let mut held = fed("a b c");
    assert_eq!(names(&held), "a b c");
    let generation = held.generation();
    held.take_in(window(2, "d"));
    assert_eq!((names(&held).as_str(), held.seen().list), ("d", Some(2)));
    assert!(held.generation() > generation, "the command bar asks again");
}

/// Removals from the bottom up, then the rest from the top down: grouped by kind or counted in the
/// list as it was, these make another list.
#[test]
fn changes_are_applied_one_after_another() {
    let mut held = fed("a b c d e");
    let mut changed = row("c");
    let SnapshotRow::Flat { row: flat } = &mut changed else {
        unreachable!()
    };
    flat.unread = true;
    held.take_in(changes(
        1,
        2,
        vec![
            ListOp::Remove { at: 3 },
            ListOp::Remove { at: 1 },
            ListOp::Insert {
                at: 0,
                row: row("x"),
            },
            ListOp::Replace {
                at: 2,
                row: changed,
            },
            ListOp::Insert {
                at: 3,
                row: row("y"),
            },
        ],
    ));
    assert_eq!(names(&held), "x a c y e");
    assert!(matches!(&held.rows[2], SnapshotRow::Flat { row } if row.unread));
    assert_eq!(held.seen().list, Some(2));
}

#[test]
fn changes_to_other_rows_are_left_and_everything_is_asked_for() {
    let mut held = fed("a b");
    held.take_in(changes(7, 8, vec![ListOp::Remove { at: 0 }]));
    assert_eq!((names(&held).as_str(), held.seen().list), ("a b", None));
    held.take_in(window(9, "b"));
    assert_eq!((names(&held).as_str(), held.seen().list), ("b", Some(9)));
}

#[test]
fn an_answer_without_changes_is_still_an_answer() {
    let mut held = fed("a b");
    held.take_in(changes(1, 2, Vec::new()));
    assert_eq!(names(&held), "a b");
    assert_eq!(held.fed_revision(), Some(2));
}

/// What the scroller asks by is `total` against the rows held, whichever way they came.
#[test]
fn whether_more_rows_follow_is_in_every_answer() {
    let mut held = fed("a b");
    assert_eq!((held.total, held.total_is_exact), (2, true));
    held.take_in(ListFeedUpdate {
        list: None,
        more: true,
        pane: None,
    });
    assert!(held.total > 2 && !held.total_is_exact);
    // The snapshot's own count says nothing about the fed rows.
    held.replace(snapshot(rows("p")));
    assert!(held.total > 2 && !held.total_is_exact);
}

#[test]
fn a_list_that_is_not_fed_is_the_cores_own_until_the_next_window() {
    let mut held = fed("a b");
    let first = held.fed_list();
    held.replace(MailboxListSnapshot {
        showing_drafts: true,
        ..snapshot(rows("found also"))
    });
    assert_eq!(names(&held), "a b", "the snapshot's rows are not drawn");
    assert!(held.showing_drafts, "the rest of it is");

    held.take_in(update(ListUpdate::Elsewhere { revision: 2 }, false));
    assert_eq!((names(&held).as_str(), held.total), ("found also", 2));
    assert_eq!((held.seen().list, held.fed_list()), (Some(2), None));
    held.replace(snapshot(rows("found")));
    assert_eq!(names(&held), "found");

    held.take_in(window(3, "a b c"));
    assert_eq!(names(&held), "a b c");
    assert_ne!(held.fed_list(), first, "back at the top");
}

/// A window nobody asked for is the same list: the reader stays where they are, with the same
/// rows picked, wherever those are now.
#[test]
fn only_a_list_the_person_opened_starts_at_its_top() {
    let mut held = fed("a b c");
    let first = held.fed_list();
    let mut selection = Selection::default();
    selection.click(&held.rows, 1, SelectMode::Replace);

    held.take_in(window(2, "x c b"));
    selection.retain_listed(&held.rows);
    assert_eq!(held.fed_list(), first);
    assert!(selection.contains(&held.rows[2]) && selection.summary().count == 1);

    held.dispatched(&Intent::ShowMore);
    held.take_in(window(3, "x c b"));
    assert_eq!(held.fed_list(), first);

    held.dispatched(&Intent::SelectFolder {
        account: "fixture".to_owned(),
        key: "sent".to_owned(),
    });
    held.take_in(changes(3, 4, Vec::new()));
    assert_eq!(held.fed_list(), first, "the old list, still on its way out");
    held.take_in(window(5, "s"));
    let sent = held.fed_list();
    assert_ne!(sent, first);
    held.take_in(window(6, "s"));
    assert_eq!(held.fed_list(), sent, "once for each time it is opened");
}

fn account(id: &str, expanded: bool) -> AccountRow {
    AccountRow {
        id: id.to_owned(),
        email: String::new(),
        name: String::new(),
        expanded,
    }
}

#[test]
fn the_pane_is_the_feeds_until_the_accounts_are_others() {
    let published = |ids: &[&str]| MailboxListSnapshot {
        accounts: ids.iter().map(|id| account(id, false)).collect(),
        unified_unread: 9,
        ..empty_mailbox()
    };
    let mut held = HeldSnapshot::new(published(&["one"]));
    held.take_in(ListFeedUpdate {
        list: None,
        more: false,
        pane: Some(ListFeedPane {
            revision: 4,
            accounts: vec![account("one", true)],
            account_folders: Vec::new(),
            unified_expanded: true,
            unified_unread: 3,
        }),
    });
    assert_eq!(held.seen().pane, Some(4));
    held.replace(published(&["one"]));
    assert!(held.accounts[0].expanded && held.unified_expanded);
    assert_eq!(held.unified_unread, 3);

    held.replace(published(&["one", "two"]));
    assert_eq!((held.accounts.len(), held.unified_unread), (2, 9));
}

#[test]
fn without_a_feed_the_snapshot_is_what_the_core_published() {
    let mut held = HeldSnapshot::new(snapshot(rows("a")));
    held.dispatched(&Intent::SelectAccount { account: None });
    held.replace(MailboxListSnapshot {
        total: 40,
        total_is_exact: false,
        ..snapshot(rows("b c"))
    });
    assert_eq!((names(&held).as_str(), held.total), ("b c", 40));
    assert!(!held.total_is_exact);
    assert_eq!((held.fed_list(), held.fed_revision()), (None, None));
}
