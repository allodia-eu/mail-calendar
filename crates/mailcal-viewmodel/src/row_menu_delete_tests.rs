//! Which Delete a row offers when a message in Trash is in another folder too.

use std::sync::Arc;

use engine_core::{
    ids::{AccountId, MailboxId},
    mail::{Mailbox, MailboxRole},
};
use mailcal_rules::{
    AccountPlaces, MenuRow, MessageKind, RowAction, RowMenu, RowMenuItem, SearchScope,
    account_places,
};

use super::{
    row_menu,
    tests::{mail, threaded_in},
};
use crate::{MailboxListSnapshot, SearchHorizon, view::AccountMessage};

/// A received message filed in each of `folders`.
fn filed(key: &str, folders: &[&str]) -> AccountMessage {
    let mut message = mail(key, folders[0], 1, key, MessageKind::Received);
    let mut row = (*message.row).clone();
    row.mailboxes = folders
        .iter()
        .map(|folder| MailboxId::try_from(*folder).unwrap())
        .collect();
    message.row = Arc::new(row);
    message
}

fn row(key: &str) -> MenuRow {
    MenuRow::Message {
        account: "a".to_owned(),
        key: key.to_owned(),
    }
}

fn menu(snapshot: &MailboxListSnapshot, keys: &[&str]) -> RowMenu {
    let rows: Vec<MenuRow> = keys.iter().map(|key| row(key)).collect();
    row_menu(snapshot, &rows, false)
}

/// The one Delete `menu` offers.
fn delete(menu: &RowMenu) -> &RowMenuItem {
    let mut found = menu.sections.iter().flatten().filter(|item| {
        matches!(
            item.action,
            RowAction::Delete | RowAction::PermanentlyDelete
        )
    });
    let item = found.next().expect("a Delete");
    assert_eq!(found.next(), None, "never both");
    item
}

#[test]
fn in_another_folder_s_list_delete_takes_a_message_out_of_that_folder() {
    let messages = [filed("m1", &["trash", "work"])];
    let menu = menu(&threaded_in("work", &messages), &["m1"]);
    assert_eq!(delete(&menu).action, RowAction::Delete);
    assert!(delete(&menu).enabled);
    assert!(!delete(&menu).stays_elsewhere);
}

#[test]
fn in_trash_the_delete_for_good_says_when_a_message_stays_in_another_folder() {
    let messages = [
        filed("both", &["trash", "work"]),
        filed("alone", &["trash"]),
    ];
    let snapshot = threaded_in("trash", &messages);
    for (keys, stays) in [
        (&["both"][..], true),
        (&["alone"][..], false),
        (&["both", "alone"][..], true),
    ] {
        let menu = menu(&snapshot, keys);
        let item = delete(&menu);
        assert_eq!(item.action, RowAction::PermanentlyDelete, "{keys:?}");
        assert!(item.enabled, "{keys:?}");
        assert_eq!(item.stays_elsewhere, stays, "{keys:?}");
    }
}

/// The account `a` with an Inbox, `work`, an Important view and a folder named Trash, which the
/// server gives `trash_role`.
fn resolved(trash_role: Option<MailboxRole>, folders_are_labels: Option<bool>) -> AccountPlaces {
    let folder = |key: &str, name: &str, role| {
        let mut mailbox = Mailbox::new(MailboxId::try_from(key).unwrap(), name);
        mailbox.role = role;
        mailbox
    };
    let mailboxes = [
        folder("inbox", "Inbox", Some(MailboxRole::Inbox)),
        folder("work", "Work", None),
        folder("important", "Important", Some(MailboxRole::Important)),
        folder("trash", "Trash", trash_role),
    ];
    account_places(
        &AccountId::try_from("a").unwrap(),
        &mailboxes,
        folders_are_labels,
    )
}

/// Whether the delete for good offered in Trash on a message filed in `folders` says it stays
/// elsewhere.
fn stays_elsewhere(folders: &[&str], places: AccountPlaces) -> bool {
    let mut snapshot = threaded_in("trash", &[filed("m1", folders)]);
    snapshot.places = vec![places];
    let menu = menu(&snapshot, &["m1"]);
    assert_eq!(delete(&menu).action, RowAction::PermanentlyDelete);
    delete(&menu).stays_elsewhere
}

/// A server that names no Trash of its own has nothing to take the message out of alone, so the
/// delete takes it from every folder, whatever the folder it is shown in is called.
#[test]
fn a_folder_only_named_trash_promises_nothing_stays() {
    let trash = Some(MailboxRole::Trash);
    let both = ["trash", "work"];
    assert!(stays_elsewhere(&both, resolved(trash, Some(false))));
    assert!(!stays_elsewhere(&both, resolved(None, Some(false))));
}

/// The server leaves the message in every mailbox but Trash, a view over other mail included.
#[test]
fn any_other_mailbox_keeps_a_message_deleted_from_trash() {
    let places = resolved(Some(MailboxRole::Trash), Some(false));
    assert!(stays_elsewhere(&["trash", "important"], places));
}

/// Labels do not keep a message deleted from Trash, and an account that is not connected does not
/// say whether its folders are labels.
#[test]
fn labels_or_an_account_not_connected_promise_nothing_stays() {
    for labels in [Some(true), None] {
        let places = resolved(Some(MailboxRole::Trash), labels);
        assert!(!stays_elsewhere(&["trash", "work"], places), "{labels:?}");
    }
}

/// A search from Trash looks through the other folders unless it is narrowed to Trash, so there
/// Delete takes a message out of the folder it was found in.
#[test]
fn a_search_from_trash_is_the_list_of_trash_only_when_narrowed_to_it() {
    let messages = [filed("m1", &["trash", "work"])];
    let mut snapshot = threaded_in("trash", &messages);
    snapshot.search_horizon = Some(SearchHorizon::AllTime);
    for (scope, expected) in [
        (SearchScope::CurrentFolder, RowAction::PermanentlyDelete),
        (SearchScope::Subfolders, RowAction::PermanentlyDelete),
        (SearchScope::CurrentMailbox, RowAction::Delete),
        (SearchScope::AllMailboxes, RowAction::Delete),
    ] {
        snapshot.search_scopes.chosen = scope;
        assert_eq!(
            delete(&menu(&snapshot, &["m1"])).action,
            expected,
            "{scope:?}"
        );
    }
}
