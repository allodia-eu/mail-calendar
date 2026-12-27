//! That the sync reads the folder through its feed, and what only a feed can say.

use engine_api::{IgnoreCommits, StreamTuning};

use crate::server::Account;

/// Without a feed the sync reads the plain stream, and nothing says so. The pass that lost its
/// connection twice leaves no session, and the next one asks for the feed before it dials.
#[tokio::test]
async fn a_feed_is_offered_while_no_session_is_connected() {
    let account = Account::holding(2).await;
    assert!(account.offers_a_feed());

    account.server().drops = vec![(0, None), (0, None)];
    assert!(!account.sync().await);

    assert!(account.offers_a_feed());
}

/// The server lists message 3 and never gives it: the folder syncs without it, and the pass says
/// how many it went without. A later pass that does not meet it again counts none.
#[tokio::test]
async fn mail_the_server_withholds_is_passed_over_and_counted_once() {
    let account = Account::holding(4).await;
    account.server().withheld.insert(3);
    let pass = || account.report_of(StreamTuning::new(2, 0), &IgnoreCommits);

    let first = pass().await;
    let second = pass().await;

    assert!(first.is_ok(), "{:?}", first.first_error());
    assert_eq!(account.held().await, ["s1", "s2", "s4"]);
    assert_eq!(first.folders[0].withheld, 1);
    assert_eq!(second.folders[0].withheld, 0);
}
