//! The mailbox-wide scopes and the menu beside the field (`docs/search.md`, rules 2 to 4).

use std::sync::{Arc, Mutex};

use mailcal_viewmodel::SearchScopeMenu;

use super::{
    Intent, SearchScope, dated,
    fakes::{FakeProvider, account, app, flat_subjects, open_folder},
};

fn two_accounts() -> Vec<crate::Account<FakeProvider>> {
    vec![
        account(
            "work",
            FakeProvider::with_trash(vec![
                dated("w1", "a", "Report from work", 1),
                dated("w2", "trash", "Report in the work trash", 4),
            ]),
        ),
        account(
            "home",
            FakeProvider::with(vec![dated("h1", "a", "Report from home", 2)]),
        ),
    ]
}

#[tokio::test]
async fn the_default_searches_the_open_account_without_its_trash() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(two_accounts(), &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SelectAccount(Some("work".to_owned())))
        .await;
    app.dispatch(open_folder("work", "a")).await;
    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;

    let snapshot = app.mailbox_list();
    assert_eq!(flat_subjects(&snapshot), ["Report from work"]);
    assert_eq!(snapshot.search_scopes.chosen, SearchScope::CurrentMailbox);
}

#[tokio::test]
async fn all_mailboxes_searches_every_account() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(two_accounts(), &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SelectAccount(Some("work".to_owned())))
        .await;
    app.dispatch(Intent::SetSearchScope(SearchScope::AllMailboxes))
        .await;
    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;

    assert_eq!(
        flat_subjects(&app.mailbox_list()),
        ["Report from home", "Report from work"]
    );
}

#[tokio::test]
async fn in_the_unified_view_the_default_searches_every_account() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(two_accounts(), &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;

    let snapshot = app.mailbox_list();
    assert_eq!(
        flat_subjects(&snapshot),
        ["Report from home", "Report from work"]
    );
    assert_eq!(snapshot.search_scopes.chosen, SearchScope::AllMailboxes);
}

#[tokio::test]
async fn a_scope_chosen_before_typing_is_kept_and_shown() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(two_accounts(), &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SelectAccount(Some("work".to_owned())))
        .await;
    app.dispatch(Intent::SetSearchScope(SearchScope::Subfolders))
        .await;

    assert_eq!(
        app.mailbox_list().search_scopes,
        SearchScopeMenu {
            offered: vec![
                SearchScope::CurrentFolder,
                SearchScope::Subfolders,
                SearchScope::CurrentMailbox,
                SearchScope::AllMailboxes,
            ],
            chosen: SearchScope::Subfolders,
        }
    );
}

/// All mailboxes picked in the unified view, where the default already reads as it, is a choice
/// of its own: opening an account during the search keeps every account in it.
#[tokio::test]
async fn all_mailboxes_picked_in_the_unified_view_outlasts_opening_an_account() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(two_accounts(), &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;
    app.dispatch(Intent::SetSearchScope(SearchScope::AllMailboxes))
        .await;
    app.dispatch(Intent::SelectAccount(Some("work".to_owned())))
        .await;

    let snapshot = app.mailbox_list();
    assert_eq!(snapshot.search_scopes.chosen, SearchScope::AllMailboxes);
    assert_eq!(
        flat_subjects(&snapshot),
        ["Report from home", "Report from work"]
    );
}

/// The scope already in force, picked again, leaves the results where they were: a client sends
/// every pick, so this is where a repeated one is told apart.
#[tokio::test]
async fn the_scope_in_force_picked_again_keeps_the_list_where_it_was() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(two_accounts(), &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;
    app.dispatch(Intent::ShowMore).await;
    let grown = *app.visible_limit.lock().unwrap();

    app.dispatch(Intent::SetSearchScope(SearchScope::CurrentMailbox))
        .await;
    assert_eq!(*app.visible_limit.lock().unwrap(), grown);
}
