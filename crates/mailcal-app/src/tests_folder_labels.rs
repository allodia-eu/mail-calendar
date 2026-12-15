//! Deleting a folder of an account whose folders are labels (Gmail's): the label is removed (the
//! engine's adapter takes the labels inside it too) and the mail is never sent to Trash
//! (`docs/folder-pane.md`, rule 26).

use std::sync::{Arc, Mutex};

use engine_api::{Label, LabelAxis, Mailbox, MailboxId};
use fakes::{FakeLabels, FakeProvider, account, app, colour, message, open_folder};
use mailcal_viewmodel::{FolderDelete, FolderRow};

use crate::{FolderIntent, Intent, reference::FolderRef, tests_fakes as fakes};

const ACCOUNT: &str = "acct-1";

fn folder(key: &str) -> FolderRef {
    FolderRef::from_parts(ACCOUNT, key.to_owned()).unwrap()
}

fn rows(app: &crate::App<FakeProvider>) -> Vec<FolderRow> {
    app.mailbox_list().account_folders[0].folders.clone()
}

/// Inbox, Archive and Trash, and a label `projects`.
fn gmail(labels: bool) -> (crate::App<FakeProvider>, Arc<Mutex<Vec<Mailbox>>>) {
    let mut provider =
        FakeProvider::with_trash(vec![message("m1", "a", "Hello")]).with_folder_tree();
    let tree = provider.folder_tree();
    {
        let mut tree = tree.lock().unwrap();
        let mut projects = Mailbox::new(MailboxId::try_from("projects").unwrap(), "projects");
        projects.kind = engine_api::MailboxKind::Label;
        tree.push(projects);
    }
    if labels {
        provider = provider.with_labels(FakeLabels::mailboxes(
            vec![colour("#e74c3c", None)],
            vec![Label::new(
                fakes::label_id(LabelAxis::Mailbox, "projects"),
                "projects",
            )],
        ));
    }
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    (app(vec![account(ACCOUNT, provider)], &surfaces), tree)
}

fn server(tree: &Arc<Mutex<Vec<Mailbox>>>, key: &str) -> Option<Mailbox> {
    tree.lock()
        .unwrap()
        .iter()
        .find(|m| m.id.as_str() == key)
        .cloned()
}

#[tokio::test]
async fn a_label_is_worded_as_one_and_a_folder_of_another_account_is_not() {
    let (labels, _) = gmail(true);
    labels.dispatch(Intent::RefreshMail).await;
    let shown = rows(&labels);
    let projects = shown.iter().find(|row| row.key == "projects").unwrap();
    assert_eq!(projects.delete, FolderDelete::Label);
    let inbox = shown.iter().find(|row| row.key == "a").unwrap();
    assert_eq!(inbox.delete, FolderDelete::Trash);

    let (plain, _) = gmail(false);
    plain.dispatch(Intent::RefreshMail).await;
    assert!(
        rows(&plain)
            .iter()
            .all(|row| row.delete == FolderDelete::Trash)
    );
}

#[tokio::test]
async fn deleting_a_label_removes_it_and_files_nothing_in_trash() {
    let (app, tree) = gmail(true);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder(ACCOUNT, "projects")).await;

    app.dispatch(Intent::Folders(FolderIntent::Delete(folder("projects"))))
        .await;

    assert!(server(&tree, "projects").is_none());
    assert!(
        tree.lock()
            .unwrap()
            .iter()
            .all(|m| m.parent.as_ref().map(MailboxId::as_str) != Some("trash")),
        "nothing is filed in Trash"
    );
    assert!(rows(&app).iter().all(|row| row.key != "projects"));
    assert_eq!(
        app.mailbox_list().selected,
        None,
        "the open label gives way"
    );
}
