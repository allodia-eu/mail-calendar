//! A first download, or a folder read anew, whose connection drops partway.

use std::sync::Mutex;

use engine_api::{StreamTuning, SyncCommit};

use crate::server::{Account, since};

/// The first attempt stores message 6 and a checkpoint, and 6 is expunged as its connection
/// drops; the second stores a checkpoint of its own and drops too.
#[tokio::test]
async fn a_message_expunged_as_a_first_download_was_cut_off_twice_does_not_stay() {
    let account = Account::holding(6).await;
    account.server().drops = vec![(1, Some(6)), (1, None)];

    assert!(!account.sync().await);
    assert!(account.sync().await);
    assert!(account.sync().await);

    assert_eq!(account.held().await, ["s1", "s2", "s3", "s4", "s5"]);
}

/// The attempt that goes on counts the messages it has left as its total, while the pass counts
/// every message it has stored.
#[tokio::test]
async fn a_download_that_goes_on_after_a_drop_does_not_count_past_its_total() {
    let account = Account::holding(6).await;
    account.server().drops = vec![(1, None)];
    let tuning = StreamTuning::new(2, 0).within(since(2026, 1));
    let seen = Mutex::new(Vec::new());
    let observer = |commit: &SyncCommit<'_>| {
        // Each checkpoint is a commit of its own, behind the messages it covers.
        if !commit.upserted.is_empty() {
            seen.lock().unwrap().push((commit.fetched, commit.total));
        }
    };

    assert!(account.sync_with(tuning, &observer).await);

    let seen = seen.into_inner().unwrap();
    assert_eq!(seen, [(2, Some(6)), (4, Some(6)), (6, Some(6))]);
}

/// The store holds message 2 from an earlier pass, and 2 is expunged before the folder is read
/// anew, as a change of the sync depth does. The attempt after the drop reads the rest of the
/// folder alone, and the server names only what was expunged since the reading began.
#[tokio::test]
async fn a_message_expunged_before_a_folder_was_read_anew_does_not_stay_when_that_is_cut_off() {
    let account = Account::holding(6).await;
    assert!(account.sync().await);
    account.server().expunge(2);
    account
        .engine
        .clear_mail_cursors(&account.id)
        .await
        .unwrap();
    account.server().drops = vec![(1, None)];

    assert!(account.sync().await);
    assert!(account.sync().await);

    assert_eq!(account.held().await, ["s1", "s3", "s4", "s5", "s6"]);
}

/// The same with no drop: the folder is listed whole, so the pass itself removes the message.
#[tokio::test]
async fn a_message_expunged_before_a_folder_was_read_anew_does_not_stay() {
    let account = Account::holding(6).await;
    assert!(account.sync().await);
    account.server().expunge(2);
    account
        .engine
        .clear_mail_cursors(&account.id)
        .await
        .unwrap();

    assert!(account.sync().await);

    assert_eq!(account.held().await, ["s1", "s3", "s4", "s5", "s6"]);
}
