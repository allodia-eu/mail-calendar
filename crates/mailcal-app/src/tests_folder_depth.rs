//! Holding one folder further back than its account (`docs/folder-pane.md`, rule 36).

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use mailcal_viewmodel::MoreOnServer;

use super::*;
use crate::{FolderRef, MailboxConnector};

pub(super) fn inbox() -> FolderRef {
    FolderRef {
        account: AccountId::try_from("acct").unwrap(),
        key: "inbox".to_owned(),
    }
}

/// The on-demand connector of a host: a provider bound to one folder, and a note of which.
struct FolderConnector {
    provider: WindowProvider,
    connected: Arc<Mutex<Vec<String>>>,
    /// Whether the connection to a folder fails, as with the network gone.
    unreachable: Arc<AtomicBool>,
}

#[async_trait::async_trait]
impl MailboxConnector<WindowProvider> for FolderConnector {
    async fn connect_folder(
        &self,
        _account: &AccountId,
        mailbox_key: &str,
    ) -> Option<WindowProvider> {
        self.connected.lock().unwrap().push(mailbox_key.to_owned());
        (!self.unreachable.load(Ordering::SeqCst)).then(|| self.provider.clone())
    }
}

/// An account at three months over a folder holding mail 1, 4 and 7 months old.
pub(super) async fn bounded_app(provider: WindowProvider) -> App<WindowProvider> {
    bounded_app_noting_connects(provider).await.0
}

/// As [`bounded_app`], with the folders the app connected a provider to since it was set up.
async fn bounded_app_noting_connects(
    provider: WindowProvider,
) -> (App<WindowProvider>, Arc<Mutex<Vec<String>>>) {
    let (app, connected, _) = bounded_app_reaching(provider).await;
    (app, connected)
}

/// As [`bounded_app_noting_connects`], with the switch that makes folders unreachable.
pub(super) async fn bounded_app_reaching(
    provider: WindowProvider,
) -> (
    App<WindowProvider>,
    Arc<Mutex<Vec<String>>>,
    Arc<AtomicBool>,
) {
    let connected = Arc::new(Mutex::new(Vec::new()));
    let unreachable = Arc::new(AtomicBool::new(false));
    let connector = FolderConnector {
        provider: provider.clone(),
        connected: Arc::clone(&connected),
        unreachable: Arc::clone(&unreachable),
    };
    let app = test_app_connecting(vec![account("acct", provider)], Some(Box::new(connector)));
    app.set_account_sync_depth("acct", 3).await;
    app.dispatch(super::super::Intent::RefreshMail).await;
    connected.lock().unwrap().clear();
    (app, connected, unreachable)
}

pub(super) fn folder_months(app: &App<WindowProvider>) -> u16 {
    u16::from(app.effective_folder_depth("acct", "inbox"))
}

#[tokio::test]
async fn each_press_holds_the_folder_one_step_further_back_and_fetches_it() {
    let app = bounded_app(window_provider()).await;
    assert_eq!(stored_keys(&app, "acct").await, vec!["recent"]);

    app.fetch_older_in_folder(&inbox()).await;
    assert_eq!(folder_months(&app), 6);
    assert_eq!(stored_keys(&app, "acct").await, vec!["middle", "recent"]);

    app.fetch_older_in_folder(&inbox()).await;
    assert_eq!(folder_months(&app), 9);
    assert_eq!(
        stored_keys(&app, "acct").await,
        vec!["middle", "old", "recent"]
    );

    assert_eq!(
        account_depth(&app, "acct").await,
        3,
        "the account's depth is untouched"
    );
}

#[tokio::test]
async fn a_press_syncs_the_one_folder_and_not_the_account() {
    let (app, connected) = bounded_app_noting_connects(window_provider()).await;

    app.fetch_older_in_folder(&inbox()).await;

    assert_eq!(
        *connected.lock().unwrap(),
        vec!["inbox"],
        "one folder is refreshed, through a provider bound to it",
    );
    assert_eq!(stored_keys(&app, "acct").await, vec!["middle", "recent"]);
}

#[tokio::test]
async fn a_folder_held_in_full_has_no_further_step() {
    let app = bounded_app(window_provider()).await;
    for _ in 0..5 {
        app.fetch_older_in_folder(&inbox()).await;
    }
    assert_eq!(folder_months(&app), 0, "3, 6, 9, 12, 24 then all mail");

    app.fetch_older_in_folder(&inbox()).await;

    assert_eq!(folder_months(&app), 0);
}

#[tokio::test]
async fn an_account_nobody_listed_holds_no_folder_back() {
    let app = bounded_app(window_provider()).await;
    let elsewhere = FolderRef {
        account: AccountId::try_from("other").unwrap(),
        key: "inbox".to_owned(),
    };

    app.fetch_older_in_folder(&elsewhere).await;

    assert_eq!(app.deeper_folder_windows(&elsewhere.account), vec![]);
}

#[tokio::test]
async fn lowering_the_accounts_depth_keeps_the_mail_a_deepened_folders_window_admits() {
    let app = bounded_app(window_provider()).await;
    app.set_account_sync_depth("acct", 6).await;
    app.fetch_older_in_folder(&inbox()).await;
    assert_eq!(folder_months(&app), 9);
    assert_eq!(
        stored_keys(&app, "acct").await,
        vec!["middle", "old", "recent"]
    );

    // Offline, so only the local prune acts and no re-snapshot can put mail back.
    app.dispatch(super::super::Intent::ReportNetworkReachable(false))
        .await;

    app.update_account_sync_depth("acct", 3).await;

    assert_eq!(account_depth(&app, "acct").await, 3);
    assert_eq!(
        stored_keys(&app, "acct").await,
        vec!["middle", "old", "recent"],
        "the prune keeps what the folder's own window admits",
    );
}

#[tokio::test]
async fn widening_the_account_past_a_deepened_folder_lets_it_follow_the_account_again() {
    let app = bounded_app(window_provider()).await;
    app.fetch_older_in_folder(&inbox()).await;
    assert_eq!(app.deeper_folder_windows(&inbox().account).len(), 1);

    app.update_account_sync_depth("acct", 12).await;

    assert_eq!(app.deeper_folder_windows(&inbox().account), vec![]);
    assert_eq!(folder_months(&app), 12);
}

#[tokio::test]
async fn removing_the_account_forgets_its_deepened_folders() {
    let app = bounded_app(window_provider()).await;
    app.fetch_older_in_folder(&inbox()).await;

    app.remove_account(&inbox().account).await;
    app.add_account(account("acct", window_provider())).await;

    assert_eq!(app.deeper_folder_windows(&inbox().account), vec![]);
    assert_eq!(folder_months(&app), expected_default_depth());
}

#[tokio::test]
async fn a_folder_the_server_no_longer_lists_is_forgotten_after_a_pass() {
    let app = bounded_app(window_provider()).await;
    app.sync_settings
        .lock()
        .unwrap()
        .set_folder_override("acct", "deleted", SyncDepth::AllTime);
    app.sync_settings
        .lock()
        .unwrap()
        .set_folder_override("acct", "inbox", SyncDepth::Months(6));

    app.dispatch(super::super::Intent::RefreshMail).await;

    let kept: Vec<_> = app
        .deeper_folder_windows(&inbox().account)
        .into_iter()
        .map(|(mailbox, _)| mailbox.key().as_str().to_owned())
        .collect();
    assert_eq!(kept, vec!["inbox"]);
}

#[tokio::test]
async fn an_empty_bounded_folder_offers_to_fetch_older_mail_until_it_is_held_in_full() {
    let app = bounded_app(WindowProvider::new(vec![dated_message(
        "old", "Old mail", 7,
    )]))
    .await;
    open_only_folder(&app, "acct").await;

    let more = app.mailbox_list().more_on_server;
    assert_eq!(
        more,
        Some(MoreOnServer {
            account: "acct".to_owned(),
            folder: "inbox".to_owned(),
            months: 3,
            can_fetch_older: true,
            fetching: false,
        })
    );

    app.fetch_older_in_folder(&inbox()).await;
    assert_eq!(
        app.mailbox_list().more_on_server.map(|more| more.months),
        Some(6)
    );
    assert_eq!(
        app.mailbox_list().empty_reason,
        Some(EmptyReason::OutsideSyncDepth(6))
    );

    for _ in 0..4 {
        app.fetch_older_in_folder(&inbox()).await;
    }
    let snapshot = app.mailbox_list();
    assert_eq!(snapshot.total, 1, "the old message has arrived");
    assert_eq!(snapshot.more_on_server, None);
}

#[tokio::test]
async fn an_empty_folder_held_in_full_says_it_is_empty_and_offers_nothing() {
    let app = bounded_app(WindowProvider::new(Vec::new())).await;
    for _ in 0..5 {
        app.fetch_older_in_folder(&inbox()).await;
    }
    open_only_folder(&app, "acct").await;

    let snapshot = app.mailbox_list();

    assert_eq!(snapshot.empty_reason, Some(EmptyReason::NoMail));
    assert_eq!(snapshot.more_on_server, None);
}

#[tokio::test]
async fn a_list_with_rows_offers_it_only_when_the_servers_unread_count_is_higher() {
    let more_on_server = WindowProvider::new(vec![dated_message("recent", "Recent mail", 1)]);
    let app = bounded_app(more_on_server.reporting_unread(5)).await;
    open_only_folder(&app, "acct").await;
    assert_eq!(app.mailbox_list().total, 1);
    assert_eq!(
        app.mailbox_list().more_on_server.map(|more| more.months),
        Some(3),
        "five unread on the server, one on the device",
    );

    let matching = WindowProvider::new(vec![dated_message("recent", "Recent mail", 1)]);
    let app = bounded_app(matching.reporting_unread(1)).await;
    open_only_folder(&app, "acct").await;
    assert_eq!(
        app.mailbox_list().more_on_server,
        None,
        "the device holds every unread one"
    );

    let silent = WindowProvider::new(vec![dated_message("recent", "Recent mail", 1)]);
    let app = bounded_app(silent).await;
    open_only_folder(&app, "acct").await;
    assert_eq!(
        app.mailbox_list().more_on_server,
        None,
        "no count, nothing to compare"
    );
}

#[tokio::test]
async fn the_unified_inbox_and_an_accounts_all_mail_name_no_folder_to_fetch_for() {
    let app = bounded_app(WindowProvider::new(vec![dated_message(
        "old", "Old mail", 7,
    )]))
    .await;
    app.dispatch(super::super::Intent::SelectAccount(None))
        .await;
    assert_eq!(app.mailbox_list().more_on_server, None);
    assert!(
        app.mailbox_list().empty_reason.is_some(),
        "the depth setting is still offered"
    );

    app.dispatch(super::super::Intent::SelectAccount(Some("acct".to_owned())))
        .await;
    assert_eq!(app.mailbox_list().more_on_server, None);
}

#[tokio::test]
async fn the_intent_holds_the_folder_further_back() {
    let app = bounded_app(window_provider()).await;

    app.dispatch(super::super::Intent::FetchOlderMessages { folder: inbox() })
        .await;

    assert_eq!(folder_months(&app), 6);
}

#[tokio::test]
async fn a_second_press_while_the_first_still_syncs_does_not_skip_a_step() {
    let app = bounded_app(window_provider()).await;
    open_only_folder(&app, "acct").await;
    let folder = inbox();
    let first = app.fetch_older_in_folder(&folder);
    let second = async {
        // The first press has stored its step and not finished syncing when this one runs.
        tokio::task::yield_now().await;
        let running = app
            .sync_settings
            .lock()
            .unwrap()
            .is_fetching("acct", "inbox");
        app.fetch_older_in_folder(&folder).await;
        running
    };
    let ((), running) = futures::join!(first, second);

    assert!(running || folder_months(&app) == 6, "the press ran");
    assert_eq!(folder_months(&app), 6, "the second press changed nothing");
    assert!(
        !app.sync_settings
            .lock()
            .unwrap()
            .is_fetching("acct", "inbox")
    );
    assert!(
        !app.mailbox_list()
            .more_on_server
            .is_some_and(|more| more.fetching)
    );
}

#[tokio::test]
async fn the_snapshot_says_a_fetch_runs_until_it_ends() {
    let app = bounded_app(WindowProvider::new(vec![dated_message(
        "old", "Old mail", 7,
    )]))
    .await;
    open_only_folder(&app, "acct").await;
    app.sync_settings
        .lock()
        .unwrap()
        .start_fetch("acct", "inbox", SyncDepth::Months(6));
    app.rebuild_snapshot().await;

    assert!(app.mailbox_list().more_on_server.unwrap().fetching);

    app.sync_settings.lock().unwrap().end_fetch("acct", "inbox");
    app.rebuild_snapshot().await;
    assert!(!app.mailbox_list().more_on_server.unwrap().fetching);
}

#[tokio::test]
async fn the_notice_stays_up_while_its_folder_is_fetched() {
    let app = bounded_app(WindowProvider::new(vec![dated_message(
        "old", "Old mail", 7,
    )]))
    .await;
    open_only_folder(&app, "acct").await;
    let account = AccountId::try_from("acct").unwrap();
    // A running sync makes the list read as one whose first download is still to come.
    app.note_first_download(&account, true);
    app.rebuild_snapshot().await;
    assert_eq!(
        app.mailbox_list().empty_reason,
        None,
        "nothing is claimed yet"
    );
    assert_eq!(app.mailbox_list().more_on_server, None);

    app.sync_settings
        .lock()
        .unwrap()
        .start_fetch("acct", "inbox", SyncDepth::Months(6));
    app.rebuild_snapshot().await;

    let snapshot = app.mailbox_list();
    assert_eq!(
        snapshot.empty_reason,
        Some(EmptyReason::OutsideSyncDepth(6))
    );
    assert!(snapshot.more_on_server.is_some_and(|more| more.fetching));
}

#[tokio::test]
async fn only_gmails_synthetic_archive_cannot_be_fetched_further_back() {
    let mut inbox_box =
        engine_api::Mailbox::new(MailboxId::try_from("ALL_MAIL").unwrap(), "Archive");
    inbox_box.role = Some(engine_api::MailboxRole::Archive);
    assert!(!crate::sync_settings::can_fetch_further_back(&inbox_box));
    inbox_box.id = MailboxId::try_from("Archive").unwrap();
    assert!(
        crate::sync_settings::can_fetch_further_back(&inbox_box),
        "another Archive can be deepened"
    );
    let mut plain = engine_api::Mailbox::new(MailboxId::try_from("ALL_MAIL").unwrap(), "x");
    plain.role = None;
    assert!(crate::sync_settings::can_fetch_further_back(&plain));
}

#[tokio::test]
async fn a_user_deepened_folder_is_not_narrowed_by_a_review_window() {
    let app = bounded_app(window_provider()).await;
    let mailbox = MailboxId::try_from("inbox").unwrap();
    app.sync_settings
        .lock()
        .unwrap()
        .set_folder_override("acct", "inbox", SyncDepth::Months(24));
    app.dispatch(super::super::Intent::RefreshMail).await;
    let account = inbox().account;
    app.held_deeper().insert(
        account.clone(),
        (
            vec![mailbox.clone()],
            crate::sync::sync_window(SyncDepth::Months(6)),
        ),
    );

    let windows = app.mailbox_windows_for(&account);

    assert_eq!(
        windows.window_for(&mailbox),
        crate::sync::sync_window(SyncDepth::Months(24)),
        "the wider of the two windows wins",
    );
    app.engine
        .prune_account_mail_outside_window(&account, windows)
        .await
        .unwrap();
    assert_eq!(
        stored_keys(&app, "acct").await,
        vec!["middle", "old", "recent"]
    );
}
