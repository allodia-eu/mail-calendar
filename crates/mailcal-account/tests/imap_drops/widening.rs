//! A folder held further back than before: only its older mail is read, whatever drops meanwhile.

use std::sync::Mutex;

use engine_api::{StreamTuning, SyncCommit};

use crate::server::{Account, since};

/// The folder's January mail is messages 1 to 4, and March's, held already, 5 to 8.
async fn holding_march() -> Account {
    let account = Account::holding_old(8, 4).await;
    assert!(account.sync_since(since(2026, 3)).await);
    assert_eq!(account.held().await, ["s5", "s6", "s7", "s8"]);
    account.server().asked.clear();
    account
}

const ALL: [&str; 8] = ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"];

#[tokio::test]
async fn older_mail_is_fetched_without_the_mail_already_held() {
    let account = holding_march().await;

    assert!(account.sync_since(since(2026, 1)).await);

    assert_eq!(account.held().await, ALL);
    let server = account.server();
    assert!(server.asked.iter().any(|asked| asked.contains(" BEFORE ")));
    assert_eq!(server.fetched(), [3, 4, 1, 2]);
}

/// The second attempt goes on below the last checkpoint, and the total is the whole of the older
/// mail, not what was left.
#[tokio::test]
async fn older_mail_goes_on_from_its_last_checkpoint_after_a_drop() {
    let account = holding_march().await;
    account.server().drops = vec![(1, None)];
    let seen = Mutex::new(Vec::new());
    let observer = |commit: &SyncCommit<'_>| {
        if commit.widening {
            seen.lock().unwrap().push((commit.fetched, commit.total));
        }
    };
    let tuning = StreamTuning::new(2, 0).within(since(2026, 1));

    assert!(account.sync_with(tuning, &observer).await);

    assert_eq!(account.held().await, ALL);
    assert_eq!(account.server().fetched(), [3, 4, 1, 2, 1, 2]);
    assert_eq!(seen.into_inner().unwrap(), [(2, Some(4)), (4, Some(4))]);
}

/// With no checkpoint yet, the older mail is read again from its newest message.
#[tokio::test]
async fn older_mail_cut_off_before_its_first_checkpoint_is_read_again() {
    let account = holding_march().await;
    account.server().drops = vec![(0, None)];

    assert!(account.sync_since(since(2026, 1)).await);

    assert_eq!(account.held().await, ALL);
    assert_eq!(account.server().fetched(), [3, 4, 3, 4, 1, 2]);
}

/// The folder's own cursor stays where it was, so the next pass names what was expunged since,
/// the older mail included.
#[tokio::test]
async fn an_older_message_expunged_between_two_attempts_does_not_stay() {
    let account = holding_march().await;
    account.server().drops = vec![(1, Some(4))];

    assert!(account.sync_since(since(2026, 1)).await);
    assert!(account.sync_since(since(2026, 1)).await);

    assert_eq!(
        account.held().await,
        ["s1", "s2", "s3", "s5", "s6", "s7", "s8"]
    );
}

/// The server made the change whose answer was lost, and no pass has heard so yet. Reading more of
/// the older mail says nothing about message 8, so it stays as the person left it until the server
/// is asked what changed.
#[tokio::test]
async fn going_on_with_older_mail_does_not_undo_a_change_whose_answer_was_lost() {
    let account = holding_march().await;
    account.server().drops = vec![(1, None), (0, None)];
    assert!(!account.sync_since(since(2026, 1)).await);

    account.flag_and_lose_the_answer(8).await;
    assert_eq!(account.flagged().await, ["s8"]);
    account.server().deltas_dropped = 2;
    assert!(!account.sync_since(since(2026, 1)).await);
    assert_eq!(account.flagged().await, ["s8"]);

    assert!(account.sync_since(since(2026, 1)).await);
    assert_eq!(account.flagged().await, ["s8"]);
    assert_eq!(account.held().await, ALL);
}
