//! Queued folder changes drawn over the stored tree.

use engine_api::{Mailbox, MailboxChange, MailboxId, MailboxPlace, MailboxRole};
use mailcal_rules::{FolderRow, sorted_folder_rows, stamp_folder_actions};

use super::*;

fn id(value: &str) -> MailboxId {
    MailboxId::try_from(value).unwrap()
}

fn folder(key: &str, name: &str, parent: Option<&str>, role: Option<MailboxRole>) -> Mailbox {
    let mut mailbox = Mailbox::new(id(key), name);
    mailbox.parent = parent.map(id);
    mailbox.role = role;
    mailbox
}

/// Inbox, Trash holding `Old`, Junk, and `Work` holding `2024`.
fn stored() -> Vec<Mailbox> {
    vec![
        folder("inbox", "INBOX", None, Some(MailboxRole::Inbox)),
        folder("trash", "Trash", None, Some(MailboxRole::Trash)),
        folder("old", "Old", Some("trash"), None),
        folder("junk", "Junk", None, Some(MailboxRole::Junk)),
        folder("work", "Work", None, None),
        folder("w2024", "2024", Some("work"), None),
        folder("system", "A system label", None, None),
    ]
}

fn row<'a>(rows: &'a [FolderRow], key: &str) -> &'a FolderRow {
    rows.iter().find(|row| row.key == key).expect(key)
}

fn stamped(folders: &[Mailbox], pending: &BTreeSet<String>, manages: bool) -> Vec<FolderRow> {
    let mut rows = sorted_folder_rows(folders);
    stamp_folder_actions(&mut rows, manages, pending);
    rows
}

fn queued(op: u64, change: MailboxChange) -> QueuedFolderChange {
    QueuedFolderChange { op, change }
}

#[test]
fn a_folder_made_offline_is_drawn_where_it_was_made_and_marked_pending() {
    let (folders, pending) = with_folder_changes(
        &stored(),
        &[queued(
            7,
            MailboxChange::Create {
                name: "Receipts".into(),
                parent: Some(id("work")),
            },
        )],
    );
    let rows = stamped(&folders, &pending, true);

    let made = row(&rows, &pending_folder_key(7));
    assert_eq!(made.name, "Receipts");
    assert_eq!(made.parent.as_deref(), Some("work"));
    assert!(made.pending);
    // Nothing may be built on a folder the server does not have yet.
    assert!(!made.editable && !made.accepts_folders && !made.accepts_messages);
}

#[test]
fn a_queued_rename_and_move_show_at_once_and_hold_the_whole_branch() {
    let (folders, pending) = with_folder_changes(
        &stored(),
        &[queued(
            1,
            MailboxChange::Update {
                target: id("work"),
                seen: MailboxPlace {
                    name: "Work".into(),
                    parent: None,
                },
                name: "Clients".into(),
                parent: Some(id("inbox")),
            },
        )],
    );
    let rows = stamped(&folders, &pending, true);

    let moved = row(&rows, "work");
    assert_eq!(moved.name, "Clients");
    assert_eq!(moved.parent.as_deref(), Some("inbox"));
    assert!(moved.pending);
    // On IMAP the child's key moves with its parent, so the child waits too.
    assert!(row(&rows, "w2024").pending);
    assert!(!row(&rows, "w2024").editable);
}

#[test]
fn a_trashed_folder_shows_in_trash_and_a_deleted_one_is_gone_with_its_children() {
    let (folders, pending) = with_folder_changes(
        &stored(),
        &[
            queued(
                1,
                MailboxChange::Trash {
                    target: id("w2024"),
                    seen: MailboxPlace {
                        name: "2024".into(),
                        parent: Some(id("work")),
                    },
                    trash: id("trash"),
                },
            ),
            queued(2, MailboxChange::Delete { target: id("work") }),
        ],
    );
    let rows = stamped(&folders, &pending, true);

    assert!(row(&rows, "w2024").in_trash);
    assert_eq!(row(&rows, "w2024").parent.as_deref(), Some("trash"));
    assert!(rows.iter().all(|row| row.key != "work"));
}

#[test]
fn a_change_to_a_folder_the_list_does_not_hold_draws_nothing() {
    let (folders, pending) = with_folder_changes(
        &stored(),
        &[queued(
            1,
            MailboxChange::Update {
                target: id("gone"),
                seen: MailboxPlace {
                    name: "Gone".into(),
                    parent: None,
                },
                name: "Back".into(),
                parent: None,
            },
        )],
    );
    assert_eq!(folders, stored());
    assert!(pending.is_empty());
}
