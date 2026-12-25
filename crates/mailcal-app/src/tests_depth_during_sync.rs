//! A depth made shallower while a sync of the account's mail is running: that sync goes on under
//! the depth it was started with, and what it stores beyond the new one must not stay.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use super::{folder_depth::*, *};

#[tokio::test]
async fn narrowing_during_a_sync_leaves_only_what_the_new_depth_admits() {
    let provider = window_provider();
    let hold = Arc::clone(&provider.hold);
    let (app, ..) = bounded_app_reaching(provider).await;
    let app = Arc::new(app);
    app.set_account_sync_depth("acct", 6).await;
    // The sync is still at the folder list, so it holds none of the mail yet.
    hold.armed_at_folders.store(true, Ordering::SeqCst);
    let deeper = tokio::spawn({
        let app = Arc::clone(&app);
        async move { app.dispatch(crate::Intent::RefreshMail).await }
    });
    hold.started.notified().await;

    let narrowing = tokio::spawn({
        let app = Arc::clone(&app);
        async move { app.update_account_sync_depth("acct", 3).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    hold.release.notify_one();
    deeper.await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), narrowing)
        .await
        .expect("the narrowing ends once the sync has")
        .unwrap();

    assert_eq!(stored_keys(&app, "acct").await, vec!["recent"]);

    app.fetch_older_in_folder(&inbox()).await;
    assert_eq!(
        stored_keys(&app, "acct").await,
        vec!["middle", "recent"],
        "the older mail can be fetched again"
    );
}
