//! Which Delete a row offers when a message in Trash is in another folder too.

use std::sync::Arc;

use engine_core::ids::MailboxId;

use super::super::{
    RowMenu, RowMenuItem, row_menu,
    tests::{mail, places, threaded_in},
};
use crate::{MailboxListSnapshot, MenuRow, MessageKind, RowAction, view::AccountMessage};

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

#[test]
fn a_label_on_a_message_in_trash_is_no_other_folder() {
    let messages = [filed("m1", &["trash", "work"])];
    let mut snapshot = threaded_in("trash", &messages);
    let mut labels_only = places();
    labels_only.beside_trash = Vec::new();
    snapshot.places = vec![labels_only];
    let menu = menu(&snapshot, &["m1"]);
    assert_eq!(delete(&menu).action, RowAction::PermanentlyDelete);
    assert!(!delete(&menu).stays_elsewhere);
}
