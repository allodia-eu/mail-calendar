//! A folder change whose answer was lost, and one that waits behind an older one: neither is a
//! refusal, and only the first has anything to tell the person.

use std::sync::atomic::Ordering;

use mailcal_viewmodel::{FolderAction, FolderProblem};

use super::{Intent, account_id, folder, go_offline, provider, row, rows, server, tree_app};
use crate::FolderIntent;

fn rename(name: &str) -> Intent {
    Intent::Folders(FolderIntent::Rename {
        folder: folder("projects"),
        name: name.into(),
    })
}

fn create(name: &str) -> Intent {
    Intent::Folders(FolderIntent::Create {
        account: account_id(),
        parent: None,
        name: name.into(),
    })
}

#[tokio::test]
async fn a_change_never_confirmed_says_so_and_the_pane_shows_what_the_server_has() {
    let provider = provider();
    let (tree, unanswered) = (provider.folder_tree(), provider.unanswered_switch());
    let app = tree_app(provider);
    app.dispatch(Intent::RefreshMail).await;

    // The answer is lost, and another device's rename shows that the list was read again.
    unanswered.store(true, Ordering::SeqCst);
    tree.lock()
        .unwrap()
        .iter_mut()
        .find(|m| m.id.as_str() == "projects")
        .unwrap()
        .name = "Clients".into();
    app.dispatch(create("Travel")).await;

    let notice = app.folder_notice().expect("the person is told");
    assert_eq!(notice.problem, FolderProblem::Unconfirmed);
    assert_eq!(notice.action, FolderAction::Create);
    assert_eq!(notice.folder, "Travel");
    let drawn = rows(&app);
    assert_eq!(row(&drawn, "projects").name, "Clients", "read again");
    assert!(drawn.iter().all(|row| !row.pending), "nothing repeats it");
}

#[tokio::test]
async fn a_waiting_change_never_confirmed_says_so_once_it_was_sent() {
    let provider = provider();
    let (fail, unanswered) = (provider.failure_switch(), provider.unanswered_switch());
    let app = tree_app(provider);
    app.dispatch(Intent::RefreshMail).await;
    go_offline(&app, &fail).await;
    app.dispatch(rename("Clients")).await;
    assert!(app.folder_notice().is_none());

    fail.store(false, Ordering::SeqCst);
    unanswered.store(true, Ordering::SeqCst);
    app.dispatch(Intent::ReportNetworkReachable(true)).await;

    let notice = app.folder_notice().expect("the person is told");
    assert_eq!(notice.problem, FolderProblem::Unconfirmed);
    assert_eq!(notice.action, FolderAction::Rename);
    assert!(rows(&app).iter().all(|row| !row.pending));
}

/// The network is back, but the older change waits out its delay: the newer one waits with it.
#[tokio::test]
async fn a_change_behind_a_waiting_one_waits_and_is_not_refused() {
    let provider = provider();
    let (tree, fail) = (provider.folder_tree(), provider.failure_switch());
    let app = tree_app(provider);
    app.dispatch(Intent::RefreshMail).await;
    go_offline(&app, &fail).await;
    app.dispatch(create("Travel")).await;
    fail.store(false, Ordering::SeqCst);

    app.dispatch(rename("Clients")).await;

    assert!(app.folder_notice().is_none(), "waiting is not refused");
    let drawn = row(&rows(&app), "projects");
    assert_eq!(drawn.name, "Clients");
    assert!(drawn.pending);

    app.dispatch(Intent::ReportNetworkReachable(true)).await;
    assert_eq!(server(&tree, "projects").unwrap().name, "Clients");
    assert!(server(&tree, "made-Travel").is_some());
    assert!(app.folder_notice().is_none());
    assert!(rows(&app).iter().all(|row| !row.pending));
}
