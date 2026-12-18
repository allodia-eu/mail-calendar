//! The row menu's Move submenu over a real snapshot (`docs/row-actions.md`, rule 11): the
//! account's folders without the one on screen, and the folders its mail last went to first, kept
//! across a restart and forgotten with the account.

use std::sync::{Arc, Mutex};

use engine_api::{AccountId, Mailbox, MailboxId};
use mailcal_viewmodel::{RowAction, SubmenuItem};
use tempfile::TempDir;

use crate::{
    App, FolderIntent, Intent,
    reference::{FolderRef, RowRef},
    tests_fakes::{FakeProvider, account, app, app_with_prefs, message, msg, open_folder},
};

const ACCOUNT: &str = "acct-1";

/// Inbox `a`, Trash and the custom `projects` and `receipts`, two messages in the Inbox.
fn provider() -> FakeProvider {
    let provider =
        FakeProvider::with_trash(vec![message("m1", "a", "One"), message("m2", "a", "Two")])
            .with_folder_tree();
    for (key, name) in [("projects", "Projects"), ("receipts", "Receipts")] {
        provider
            .folder_tree()
            .lock()
            .unwrap()
            .push(Mailbox::new(MailboxId::try_from(key).unwrap(), name));
    }
    provider
}

/// The Move item over message `key`: whether it responds, its recent folders, its tree.
fn move_menu(app: &App<FakeProvider>, key: &str) -> (bool, Vec<String>, Vec<String>) {
    let menu = app.row_menu(&[RowRef::Message(msg(ACCOUNT, key))]);
    let item = menu
        .sections
        .iter()
        .flatten()
        .find(|item| item.action == RowAction::MoveToFolder)
        .expect("a Move item");
    let (mut recent, mut tree) = (Vec::new(), Vec::new());
    for entry in item
        .submenu
        .iter()
        .flat_map(|s| s.sections.iter().flatten())
    {
        match entry {
            SubmenuItem::RecentFolder(folder) => recent.push(folder.key.clone()),
            SubmenuItem::Folder(folder) => tree.push(folder.key.clone()),
            _ => {}
        }
    }
    (item.enabled, recent, tree)
}

fn move_to(folder: &str) -> Intent {
    Intent::Folders(FolderIntent::MoveMessages {
        rows: vec![RowRef::Message(msg(ACCOUNT, "m1"))],
        folder: FolderRef::from_parts(ACCOUNT, folder.to_owned()).unwrap(),
    })
}

#[tokio::test]
async fn a_rows_move_submenu_lists_the_accounts_folders_but_the_one_on_screen() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account(ACCOUNT, provider())], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(open_folder(ACCOUNT, "a")).await;

    let (enabled, recent, tree) = move_menu(&app, "m1");
    assert!(enabled);
    assert!(recent.is_empty(), "nothing was moved yet");
    assert!(tree.contains(&"projects".to_owned()) && tree.contains(&"receipts".to_owned()));
    assert!(
        !tree.contains(&"a".to_owned()),
        "the folder on screen: {tree:?}"
    );
}

#[tokio::test]
async fn a_folder_mail_was_moved_to_heads_the_submenu_and_outlives_the_app() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("preferences.toml");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let first = app_with_prefs(vec![account(ACCOUNT, provider())], path.clone(), &surfaces);
    first.dispatch(Intent::RefreshMail).await;
    first.dispatch(open_folder(ACCOUNT, "a")).await;

    first.dispatch(move_to("receipts")).await;
    assert_eq!(move_menu(&first, "m2").1, ["receipts"]);
    first.settle_preferences();
    drop(first);

    let second = app_with_prefs(vec![account(ACCOUNT, provider())], path, &surfaces);
    second.dispatch(Intent::RefreshMail).await;
    second.dispatch(open_folder(ACCOUNT, "a")).await;
    assert_eq!(move_menu(&second, "m2").1, ["receipts"]);
}

#[tokio::test]
async fn a_removed_account_forgets_where_its_mail_went() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account(ACCOUNT, provider())], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(move_to("projects")).await;
    assert_eq!(app.recent_folders(ACCOUNT), ["projects"]);

    app.remove_account(&AccountId::try_from(ACCOUNT).unwrap())
        .await;
    assert_eq!(app.recent_folders(ACCOUNT), Vec::<String>::new());
}
