//! What each folder row allows, how a delete is worded, and the name check.

use engine_core::{
    ids::MailboxId,
    mail::{Mailbox, MailboxKind, MailboxRole},
};

use super::*;
use crate::sorted_folder_rows;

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

/// `stored`, where the labels the person made are of the label kind (Gmail's).
fn stored_labels() -> Vec<Mailbox> {
    let mut mailboxes = stored();
    for mailbox in &mut mailboxes {
        if matches!(mailbox.id.as_str(), "work" | "w2024") {
            mailbox.kind = MailboxKind::Label;
        }
    }
    mailboxes
}

fn row<'a>(rows: &'a [FolderRow], key: &str) -> &'a FolderRow {
    rows.iter().find(|row| row.key == key).expect(key)
}

fn stamped(folders: &[Mailbox], pending: &BTreeSet<String>, manages: bool) -> Vec<FolderRow> {
    let mut rows = sorted_folder_rows(folders);
    stamp_folder_actions(&mut rows, manages, pending);
    rows
}

#[test]
fn deleting_is_worded_by_where_the_folder_is_and_by_whether_it_is_a_label() {
    let mailboxes = stored_labels();
    let mut rows = stamped(&mailboxes, &BTreeSet::new(), true);
    assert_eq!(row(&rows, "work").delete, FolderDelete::Trash);
    assert_eq!(row(&rows, "w2024").delete, FolderDelete::Trash);

    mark_label_folders(&mut rows, &mailboxes);

    assert_eq!(row(&rows, "work").delete, FolderDelete::Label);
    assert_eq!(row(&rows, "w2024").delete, FolderDelete::Label);
    assert_eq!(
        row(&rows, "inbox").delete,
        FolderDelete::Trash,
        "a role folder is not a label"
    );
    assert_eq!(
        row(&rows, "system").delete,
        FolderDelete::Trash,
        "a label the account made itself cannot be deleted, so it is not worded as one"
    );
}

#[test]
fn a_folder_in_trash_is_deleted_for_good() {
    let rows = stamped(
        &[
            folder("trash", "Trash", None, Some(MailboxRole::Trash)),
            folder("old", "Old", Some("trash"), None),
        ],
        &BTreeSet::new(),
        true,
    );
    assert_eq!(row(&rows, "old").delete, FolderDelete::Permanent);
}

#[test]
fn role_folders_keep_their_place_and_junk_takes_no_mail_by_drop() {
    let rows = stamped(&stored(), &BTreeSet::new(), true);

    let inbox = row(&rows, "inbox");
    assert!(!inbox.editable, "the app names and places a role folder");
    assert!(inbox.accepts_folders && inbox.accepts_messages);
    let trash = row(&rows, "trash");
    assert!(
        !trash.accepts_folders,
        "a folder goes to Trash by being deleted"
    );
    assert!(trash.accepts_messages);
    assert!(
        !row(&rows, "junk").accepts_messages,
        "spam is a report, not a move"
    );
    let work = row(&rows, "work");
    assert!(work.editable && work.accepts_folders && work.accepts_messages);
}

#[test]
fn important_is_a_view_of_mail_filed_elsewhere_so_it_takes_nothing() {
    // On Gmail a move into a label takes the message out of every other one, so a drop on
    // Important would empty the Inbox of it.
    let rows = stamped(
        &[folder(
            "IMPORTANT",
            "IMPORTANT",
            None,
            Some(MailboxRole::Important),
        )],
        &BTreeSet::new(),
        true,
    );

    let important = row(&rows, "IMPORTANT");
    assert!(!important.editable && !important.accepts_folders && !important.accepts_messages);
}

#[test]
fn a_folder_in_trash_can_be_restored_but_takes_no_new_subfolders() {
    let rows = stamped(&stored(), &BTreeSet::new(), true);

    let old = row(&rows, "old");
    assert!(old.in_trash);
    assert!(old.editable, "moving it out is how it comes back");
    assert!(!old.accepts_folders);
    assert!(!row(&rows, "work").in_trash);
}

#[test]
fn an_account_that_cannot_change_folders_offers_nothing_but_mail_drops() {
    let rows = stamped(&stored(), &BTreeSet::new(), false);

    assert!(rows.iter().all(|row| !row.editable && !row.accepts_folders));
    assert!(row(&rows, "work").accepts_messages);
}

#[test]
fn a_folder_the_server_will_not_build_in_offers_no_subfolder_but_takes_mail() {
    // Gmail's Inbox: a system label, which no label can be nested under.
    let mut folders = stored();
    folders[0].accepts_children = false;
    let rows = stamped(&folders, &BTreeSet::new(), true);

    let inbox = row(&rows, "inbox");
    assert!(!inbox.accepts_folders, "the server would refuse it");
    assert!(inbox.accepts_messages);
    assert!(row(&rows, "work").accepts_folders);
}

#[test]
fn a_folder_that_only_holds_folders_takes_no_mail_but_takes_folders() {
    // An IMAP `\Noselect` level: the server refuses any message filed in it.
    let mut folders = stored();
    folders[4].selectable = false;
    let rows = stamped(&folders, &BTreeSet::new(), true);

    let work = row(&rows, "work");
    assert!(!work.accepts_messages, "the server would refuse it");
    assert!(work.accepts_folders);
    assert!(row(&rows, "w2024").accepts_messages);
}

#[test]
fn a_name_is_checked_against_its_siblings_without_case() {
    let folders = stored();
    assert_eq!(
        check_folder_name(&folders, Some("work"), "Receipts", None),
        FolderNameCheck::Valid
    );
    assert_eq!(
        check_folder_name(&folders, None, "work", None),
        FolderNameCheck::Taken
    );
    // The same name in another folder is fine.
    assert_eq!(
        check_folder_name(&folders, Some("work"), "Work", None),
        FolderNameCheck::Valid
    );
    // A folder may keep its own name, in a different case.
    assert_eq!(
        check_folder_name(&folders, None, "WORK", Some("work")),
        FolderNameCheck::Valid
    );
    assert_eq!(
        check_folder_name(&folders, None, "", None),
        FolderNameCheck::Empty
    );
    assert_eq!(
        check_folder_name(&folders, None, "Work ", None),
        FolderNameCheck::Surrounded
    );
    assert_eq!(
        check_folder_name(&folders, None, "a/b", None),
        FolderNameCheck::Separator
    );
    assert_eq!(
        check_folder_name(&folders, None, "a\u{7}b", None),
        FolderNameCheck::Control
    );
}
