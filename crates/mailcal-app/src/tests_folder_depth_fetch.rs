//! What a press of "fetch older messages" does when the refresh cannot look at the server, is
//! kept waiting, or is cancelled (`docs/folder-pane.md`, rule 36).

use std::{sync::atomic::Ordering, time::Duration};

use super::{folder_depth::*, *};

#[tokio::test]
async fn a_press_whose_folder_cannot_connect_leaves_the_depth_where_it_was() {
    let (app, connected, unreachable) =
        bounded_app_reaching(WindowProvider::new(vec![dated_message(
            "old", "Old mail", 7,
        )]))
        .await;
    open_only_folder(&app, "acct").await;
    unreachable.store(true, Ordering::SeqCst);

    app.fetch_older_in_folder(&inbox()).await;

    assert_eq!(*connected.lock().unwrap(), vec!["inbox"], "it tried");
    assert_eq!(
        folder_months(&app),
        3,
        "nothing was fetched, so nothing is held back"
    );
    assert_eq!(
        app.sync_settings.lock().unwrap().folder_overrides("acct"),
        vec![]
    );
    let more = app.mailbox_list().more_on_server.expect("the notice stays");
    assert_eq!((more.months, more.fetching), (3, false));

    unreachable.store(false, Ordering::SeqCst);
    app.fetch_older_in_folder(&inbox()).await;
    assert_eq!(
        folder_months(&app),
        6,
        "the same press works once it can connect"
    );
}

#[tokio::test]
async fn a_refresh_that_found_nothing_new_keeps_the_deeper_depth() {
    let (app, ..) = bounded_app_reaching(WindowProvider::new(vec![dated_message(
        "old", "Old mail", 7,
    )]))
    .await;

    app.fetch_older_in_folder(&inbox()).await;

    assert_eq!(
        folder_months(&app),
        6,
        "it looked, and there was nothing within six months"
    );
}

#[tokio::test]
async fn a_press_made_while_the_account_pass_holds_the_folder_still_fetches() {
    let provider = window_provider();
    let hold = std::sync::Arc::clone(&provider.hold);
    let (app, ..) = bounded_app_reaching(provider).await;
    let app = std::sync::Arc::new(app);
    hold.armed.store(true, Ordering::SeqCst);
    let pass = tokio::spawn({
        let app = std::sync::Arc::clone(&app);
        async move { app.refresh_account(&inbox().account).await }
    });
    hold.started.notified().await;

    let press = tokio::spawn({
        let app = std::sync::Arc::clone(&app);
        async move { app.fetch_older_in_folder(&inbox()).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!press.is_finished(), "the press waits for the folder");
    hold.release.notify_one();
    pass.await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), press)
        .await
        .expect("the press finishes once the folder is free")
        .unwrap();

    assert_eq!(folder_months(&app), 6);
    assert_eq!(stored_keys(&app, "acct").await, vec!["middle", "recent"]);
}

#[tokio::test]
async fn a_press_dropped_part_way_frees_the_button_and_puts_the_depth_back() {
    let provider = WindowProvider::new(vec![dated_message("old", "Old mail", 7)]);
    let hold = std::sync::Arc::clone(&provider.hold);
    let (app, ..) = bounded_app_reaching(provider).await;
    open_only_folder(&app, "acct").await;
    hold.armed.store(true, Ordering::SeqCst);

    let folder = inbox();
    let press = tokio::time::timeout(
        Duration::from_millis(200),
        app.fetch_older_in_folder(&folder),
    );
    assert!(
        press.await.is_err(),
        "the sync is still held when the future is dropped"
    );

    assert!(
        !app.sync_settings
            .lock()
            .unwrap()
            .is_fetching("acct", "inbox")
    );
    assert_eq!(folder_months(&app), 3);
    app.rebuild_snapshot().await;
    assert!(!app.mailbox_list().more_on_server.unwrap().fetching);
}

#[tokio::test]
async fn removing_an_account_forgets_what_it_was_fetching() {
    let app = bounded_app(window_provider()).await;
    app.sync_settings
        .lock()
        .unwrap()
        .start_fetch("acct", "inbox", SyncDepth::Months(6));

    app.remove_account(&inbox().account).await;

    assert!(
        !app.sync_settings
            .lock()
            .unwrap()
            .is_fetching("acct", "inbox")
    );
}

#[tokio::test]
async fn a_list_with_rows_offers_it_when_only_the_servers_total_is_higher() {
    let older_read_mail = WindowProvider::new(vec![dated_message("recent", "Recent mail", 1)]);
    let app = bounded_app(older_read_mail.reporting_unread(1).reporting_total(50)).await;
    open_only_folder(&app, "acct").await;
    assert_eq!(app.mailbox_list().total, 1);
    assert_eq!(
        app.mailbox_list().more_on_server.map(|more| more.months),
        Some(3),
        "one unread on each side, but fifty messages on the server and one on the device",
    );

    let matching = WindowProvider::new(vec![dated_message("recent", "Recent mail", 1)]);
    let app = bounded_app(matching.reporting_unread(1).reporting_total(1)).await;
    open_only_folder(&app, "acct").await;
    assert_eq!(
        app.mailbox_list().more_on_server,
        None,
        "the device holds every message the server counts"
    );
}
