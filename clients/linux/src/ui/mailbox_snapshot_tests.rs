//! The rows and the pane the list feed brings, over the snapshot the core publishes.

use mailcal_bindings::{
    AccountRow, EmptyReason, Intent, ListFeedPane, ListFeedUpdate, ListName, ListOp, ListUpdate,
    MailboxListSnapshot, SnapshotRow, ViewMode,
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

/// The unified inbox, or the folder `folder` of the account "fixture".
fn list_name(folder: Option<&str>) -> ListName {
    ListName {
        selected_account: folder.map(|_| "fixture".to_owned()),
        selected: folder.map(str::to_owned),
        showing_outbox: false,
        mode: ViewMode::Threaded,
    }
}

fn update(list: Option<ListUpdate>, more: bool) -> ListFeedUpdate {
    ListFeedUpdate {
        list,
        name: list_name(None),
        more,
        empty_reason: None,
        pane: None,
    }
}

fn window(revision: u64, names: &str) -> ListFeedUpdate {
    let rows = rows(names);
    update(Some(ListUpdate::Window { revision, rows }), false)
}

fn window_of(folder: &str, revision: u64, names: &str) -> ListFeedUpdate {
    ListFeedUpdate {
        name: list_name(Some(folder)),
        ..window(revision, names)
    }
}

/// What the core publishes of a folder.
fn published(folder: &str, names: &str) -> MailboxListSnapshot {
    MailboxListSnapshot {
        selected_account: Some("fixture".to_owned()),
        selected: Some(folder.to_owned()),
        ..snapshot(rows(names))
    }
}

fn open(folder: &str) -> Intent {
    Intent::SelectFolder {
        account: "fixture".to_owned(),
        key: folder.to_owned(),
    }
}

fn changes(base: u64, revision: u64, ops: Vec<ListOp>) -> ListFeedUpdate {
    let changes = ListUpdate::Changes {
        base,
        revision,
        ops,
    };
    update(Some(changes), false)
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
    held.take_in(update(None, true));
    assert!(held.total > 2 && !held.total_is_exact);
    // The snapshot's own count says nothing about the fed rows.
    held.replace(snapshot(rows("p")));
    assert!(held.total > 2 && !held.total_is_exact);
}

#[test]
fn a_list_that_is_not_fed_is_the_cores_own_until_the_next_window() {
    let mut held = fed("a b");
    held.replace(MailboxListSnapshot {
        showing_drafts: true,
        ..snapshot(rows("found also"))
    });
    assert_eq!(names(&held), "a b", "the snapshot's rows are not drawn");
    assert!(held.showing_drafts, "the rest of it is");

    held.take_in(update(Some(ListUpdate::Elsewhere { revision: 2 }), false));
    assert_eq!((names(&held).as_str(), held.total), ("found also", 2));
    assert_eq!((held.seen().list, held.is_fed()), (Some(2), false));
    held.replace(snapshot(rows("found")));
    assert_eq!(names(&held), "found");

    held.take_in(window(3, "a b c"));
    assert_eq!((names(&held).as_str(), held.is_fed()), ("a b c", true));
}

/// The feed can be ahead of the snapshot and behind it.
#[test]
fn a_window_of_another_list_is_kept_until_that_list_is_on_screen() {
    let mut held = fed("a b");
    held.take_in(window_of("sent", 2, "s t"));
    assert_eq!((names(&held).as_str(), held.is_fed()), ("published", false));
    assert_eq!(held.seen().list, Some(2), "taken in all the same");

    held.take_in(ListFeedUpdate {
        name: list_name(Some("sent")),
        ..changes(2, 3, vec![ListOp::Remove { at: 0 }])
    });
    held.replace(published("sent", "s t"));
    assert_eq!((names(&held).as_str(), held.is_fed()), ("t", true));

    held.replace(published("archive", "z"));
    assert_eq!((names(&held).as_str(), held.is_fed()), ("z", false));
    held.take_in(window_of("archive", 4, "z y"));
    assert_eq!(names(&held), "z y");
}

#[test]
fn a_fed_list_says_itself_why_it_is_empty() {
    let mut held = fed("a");
    held.take_in(ListFeedUpdate {
        empty_reason: Some(EmptyReason::NoMail),
        ..changes(1, 2, vec![ListOp::Remove { at: 0 }])
    });
    assert!(held.rows.is_empty());
    assert_eq!(held.empty_reason, Some(EmptyReason::NoMail));

    held.replace(MailboxListSnapshot {
        empty_reason: None,
        ..snapshot(rows("a"))
    });
    assert_eq!(held.empty_reason, Some(EmptyReason::NoMail));
    held.take_in(window(3, "b"));
    held.replace(MailboxListSnapshot {
        empty_reason: Some(EmptyReason::NoMail),
        ..snapshot(Vec::new())
    });
    assert_eq!((names(&held).as_str(), &held.empty_reason), ("b", &None));
}

/// A window nobody asked for is the same list: the reader stays where they are, with the same
/// rows picked, wherever those are now.
#[test]
fn only_a_list_the_person_opened_again_starts_at_its_top() {
    let mut held = HeldSnapshot::new(published("inbox", "a"));
    held.take_in(window_of("inbox", 1, "a b c"));
    let first = held.reopened();
    let mut selection = Selection::default();
    selection.click(&held.rows, 1, SelectMode::Replace);

    held.take_in(window_of("inbox", 2, "x c b"));
    selection.retain_listed(&held.rows);
    assert!(selection.contains(&held.rows[2]) && selection.summary().count == 1);
    held.dispatched(&Intent::ShowMore);
    held.take_in(window_of("inbox", 3, "x c b"));
    assert_eq!(held.reopened(), first);

    held.dispatched(&open("inbox"));
    held.take_in(ListFeedUpdate {
        name: list_name(Some("inbox")),
        ..changes(3, 4, Vec::new())
    });
    held.take_in(window_of("sent", 5, "s"));
    assert_eq!(held.reopened(), first, "another list is no answer");
    held.take_in(window_of("inbox", 6, "x c b"));
    let again = held.reopened();
    assert_ne!(again, first);
    held.take_in(window_of("inbox", 7, "x c b"));
    assert_eq!(held.reopened(), again, "once for each time it is opened");

    // The name on screen is what moves the list to the top of another folder.
    held.dispatched(&open("inbox"));
    held.dispatched(&open("sent"));
    held.take_in(window_of("inbox", 8, "x c b"));
    held.replace(published("sent", "s"));
    held.take_in(window_of("sent", 9, "s"));
    assert_eq!(held.reopened(), again);
}

fn account(id: &str, expanded: bool) -> AccountRow {
    AccountRow {
        id: id.to_owned(),
        email: String::new(),
        name: String::new(),
        expanded,
    }
}

/// An account just added is in the snapshot first, and a mail link that waited for it opens on
/// what the snapshot says (`AppModel::account_added`).
#[test]
fn the_pane_is_the_feeds_while_it_has_the_accounts_there_are() {
    let published = |ids: &[&str]| MailboxListSnapshot {
        accounts: ids.iter().map(|id| account(id, false)).collect(),
        unified_unread: 9,
        ..empty_mailbox()
    };
    let pane = |revision, ids: &[&str]| ListFeedUpdate {
        pane: Some(ListFeedPane {
            revision,
            accounts: ids.iter().map(|id| account(id, true)).collect(),
            account_folders: Vec::new(),
            unified_expanded: true,
            unified_unread: 3,
        }),
        ..update(None, false)
    };
    let mut held = HeldSnapshot::new(published(&[]));
    held.take_in(pane(4, &[]));
    assert_eq!((held.seen().pane, held.unified_unread), (Some(4), 3));
    held.replace(published(&["one"]));
    assert_eq!((held.accounts.len(), held.unified_unread), (1, 9));

    held.take_in(pane(5, &["one"]));
    held.replace(published(&["one"]));
    assert!(held.accounts[0].expanded && held.unified_expanded);
    assert_eq!(held.unified_unread, 3);

    // The pane can be the first to know as well.
    held.take_in(pane(6, &["one", "two"]));
    assert_eq!((held.accounts.len(), held.unified_unread), (1, 9));
    held.replace(published(&["one", "two"]));
    assert_eq!((held.accounts.len(), held.unified_unread), (2, 3));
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
    assert_eq!((held.is_fed(), held.fed_revision()), (false, None));
    assert_eq!(held.reopened(), 0);
}
