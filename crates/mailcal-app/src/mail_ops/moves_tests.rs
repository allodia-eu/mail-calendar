//! A move names the folder it takes a message out of, so what else the message carries stays
//! (`docs/labels.md`, "Moves keep labels"). Delete names none: the message leaves every folder
//! (`docs/command-bar.md`, rule 6).

use std::sync::{Arc, Mutex};

use engine_api::{MailEdit, Mailbox, MailboxId, MailboxKind, ProviderKey};
use engine_core::membership::Memberships;
use mailcal_viewmodel::RowAction;

use crate::{
    Intent,
    reference::{FolderRef, RowRef},
    tests_fakes::{FakeProvider, account, app, message, msg},
};

const ACCOUNT: &str = "gmail";

fn id(key: &str) -> MailboxId {
    MailboxId::try_from(key).unwrap()
}

fn key(key: &str) -> ProviderKey {
    ProviderKey::new(key).unwrap()
}

/// A message filed in each of `folders`, on an account that also has the user label `Label_1`.
async fn synced(folders: &[&str]) -> (crate::App<FakeProvider>, Arc<Mutex<Vec<MailEdit>>>) {
    let mut one = message("m1", folders[0], "Hello");
    one.mailboxes = Memberships::new(folders.iter().map(|folder| id(folder))).unwrap();
    let provider = FakeProvider::with_trash(vec![one]).with_folder_tree();
    for (key, kind) in [
        ("Label_1", MailboxKind::Label),
        ("projects", MailboxKind::Folder),
    ] {
        let mut mailbox = Mailbox::new(id(key), key);
        mailbox.kind = kind;
        provider.folder_tree().lock().unwrap().push(mailbox);
    }
    let edits = provider.edits();
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account(ACCOUNT, provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    (app, edits)
}

fn row() -> RowRef {
    RowRef::Message(msg(ACCOUNT, "m1"))
}

#[tokio::test]
async fn archiving_leaves_the_inbox_and_keeps_the_label() {
    let (app, edits) = synced(&["a", "Label_1"]).await;
    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(
        *edits.lock().unwrap(),
        [MailEdit::move_from(key("m1"), id("a"), id("archive"))]
    );
}

#[tokio::test]
async fn deleting_a_selection_names_no_folder_to_leave() {
    let (app, edits) = synced(&["a", "Label_1"]).await;
    app.dispatch(Intent::ActOnSelection {
        rows: vec![row()],
        action: crate::BulkAction::Delete,
    })
    .await;
    assert_eq!(
        *edits.lock().unwrap(),
        [MailEdit::move_to(key("m1"), id("trash"))]
    );
}

#[tokio::test]
async fn a_message_leaves_the_folder_the_list_shows() {
    let (app, edits) = synced(&["a", "projects"]).await;
    app.dispatch(Intent::SelectFolder {
        folder: FolderRef::from_parts(ACCOUNT, "projects".to_owned()).unwrap(),
    })
    .await;
    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(
        *edits.lock().unwrap(),
        [MailEdit::move_from(
            key("m1"),
            id("projects"),
            id("archive")
        )]
    );
}

#[tokio::test]
async fn a_message_under_labels_alone_is_moved_out_of_everything() {
    let (app, edits) = synced(&["Label_1"]).await;
    app.dispatch(Intent::Archive {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(
        *edits.lock().unwrap(),
        [MailEdit::move_to(key("m1"), id("archive"))]
    );
}

#[tokio::test]
async fn deleting_one_message_takes_it_out_of_every_folder() {
    let (app, edits) = synced(&["a", "projects"]).await;
    app.dispatch(Intent::Delete {
        message: msg(ACCOUNT, "m1"),
    })
    .await;
    assert_eq!(
        *edits.lock().unwrap(),
        [MailEdit::move_to(key("m1"), id("trash"))]
    );
}

#[tokio::test]
async fn a_message_in_trash_and_another_folder_is_deleted_out_of_that_folder() {
    let (app, edits) = synced(&["trash", "projects"]).await;
    app.dispatch(Intent::ActOnSelection {
        rows: vec![row()],
        action: crate::BulkAction::Delete,
    })
    .await;
    assert_eq!(
        *edits.lock().unwrap(),
        [MailEdit::move_to(key("m1"), id("trash"))]
    );
}

#[tokio::test]
async fn a_message_in_trash_alone_has_nowhere_to_be_deleted_to() {
    let (app, edits) = synced(&["trash"]).await;
    app.dispatch(Intent::ActOnSelection {
        rows: vec![row()],
        action: crate::BulkAction::Delete,
    })
    .await;
    assert!(edits.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_lists_of_trash_and_of_another_folder_offer_their_own_delete() {
    for (shown, offered, stays) in [
        ("projects", RowAction::Delete, false),
        ("trash", RowAction::PermanentlyDelete, true),
    ] {
        let (app, _) = synced(&["trash", "projects"]).await;
        app.dispatch(Intent::SelectFolder {
            folder: FolderRef::from_parts(ACCOUNT, shown.to_owned()).unwrap(),
        })
        .await;
        let menu = app.row_menu(&[row()]);
        let item = menu
            .sections
            .iter()
            .flatten()
            .find(|item| {
                matches!(
                    item.action,
                    RowAction::Delete | RowAction::PermanentlyDelete
                )
            })
            .expect("a Delete");
        assert_eq!(
            (item.action, item.enabled, item.stays_elsewhere),
            (offered, true, stays),
            "in {shown}"
        );
    }
}
