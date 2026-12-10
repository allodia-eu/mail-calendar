//! What an account's push is switched on: [`PushScope`], and what each scope offers the page.

use std::sync::{Arc, Mutex};

use mailcal_viewmodel::{AccountSyncRow, PushScope, SyncStrategyKind};

use crate::{
    Intent,
    tests_fakes::{FakeProvider, account, app},
};

async fn row_of(provider: FakeProvider) -> (AccountSyncRow, crate::App<FakeProvider>) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("acct", provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    let row = app.sync_settings().await.accounts.remove(0);
    (row, app)
}

#[tokio::test]
async fn an_account_whose_mail_syncs_per_folder_pushes_per_folder() {
    let (row, _) = row_of(FakeProvider::imap_idle(vec![])).await;
    assert_eq!(row.push_scope, PushScope::PerFolder { limit: 4 });
    assert!(!row.folders.is_empty(), "the folders to watch are listed");
}

#[tokio::test]
async fn an_account_one_provider_covers_pushes_as_a_whole_with_no_folder_list() {
    let (row, _) = row_of(FakeProvider::with_idle(vec![])).await;
    assert_eq!(row.push_scope, PushScope::Account);
    assert_eq!(row.strategy, SyncStrategyKind::Push, "push is the default");
    assert!(row.folders.is_empty(), "no folder is watched on its own");
    assert!(!row.at_push_limit);
}

#[tokio::test]
async fn an_account_without_push_checks_on_a_timer() {
    let (row, _) = row_of(FakeProvider::with(vec![])).await;
    assert_eq!(row.push_scope, PushScope::None);
    assert_eq!(row.folders.len(), 0);
}

#[tokio::test]
async fn the_choice_an_account_wide_push_was_stored_under_still_decides_it() {
    // Before the account had one switch it stored a strategy and a folder list. The strategy is
    // the switch now and the list is left unread, so push stays on or off as it was.
    let (_, app) = row_of(FakeProvider::with_idle(vec![])).await;
    app.set_sync_strategy("acct", SyncStrategyKind::Poll).await;
    assert_eq!(
        app.sync_settings().await.accounts[0].strategy,
        SyncStrategyKind::Poll
    );
    app.set_sync_strategy("acct", SyncStrategyKind::Push).await;
    let row = &app.sync_settings().await.accounts[0];
    assert_eq!(row.strategy, SyncStrategyKind::Push);
    assert_eq!(row.push_scope, PushScope::Account);
}

#[tokio::test]
async fn a_folder_cannot_be_watched_on_an_account_that_pushes_as_a_whole() {
    let (_, app) = row_of(FakeProvider::with_idle(vec![])).await;
    app.set_sync_strategy("acct", SyncStrategyKind::Poll).await;
    app.set_push_folder("acct", "a", true).await;
    assert_eq!(
        app.sync_settings().await.accounts[0].strategy,
        SyncStrategyKind::Poll,
        "a folder switch does not turn the account's push on",
    );
}
