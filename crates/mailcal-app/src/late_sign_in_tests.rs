//! A sync still running on the connections of an account's earlier sign-in when the account is
//! signed in again: how it ends says nothing about the new one.

use std::sync::{Arc, Mutex};

use engine_api::AccountId;
use fakes::{FakeProvider, account, app};

use crate::{Intent, tests_fakes as fakes};

/// How the account is signed in again.
#[derive(PartialEq)]
enum Again {
    /// On its own page.
    Repaired,
    /// By setting it up once more.
    Added,
}

/// Runs a refresh over `before`, held in its sync until the account has `after`'s connection and
/// its sign-in is the new one. Whether the prompt to sign in again stands at the end.
async fn signed_in_again_during_a_refresh(again: Again, raised_since: bool) -> bool {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let (before, started, release) = FakeProvider::blocking(Vec::new());
    let before = if raised_since {
        before
    } else {
        before.refusing_signin()
    };
    let app = Arc::new(app(vec![account("b", before)], &surfaces));
    let id = AccountId::try_from("b").unwrap();

    let refresh = tokio::spawn({
        let app = Arc::clone(&app);
        async move { app.dispatch(Intent::RefreshMail).await }
    });
    started.notified().await;
    let after = account("b", FakeProvider::new());
    if again == Again::Repaired {
        app.add_account_deferred(after).await;
        app.clear_signin_expired(&id);
    } else {
        app.add_new_account_deferred(after).await;
    }
    if raised_since {
        app.note_signin_expired(&id);
    }
    release.notify_one();
    refresh.await.unwrap();
    !app.connectivity().signin_expired_accounts.is_empty()
}

#[tokio::test]
async fn a_refusal_of_the_sign_in_before_does_not_ask_for_the_new_one_again() {
    assert!(!signed_in_again_during_a_refresh(Again::Repaired, false).await);
    assert!(!signed_in_again_during_a_refresh(Again::Added, false).await);
}

/// The same the other way round: what the old connections still reached is no proof that the new
/// sign-in works.
#[tokio::test]
async fn an_answer_to_the_sign_in_before_does_not_retract_the_new_ones_prompt() {
    assert!(signed_in_again_during_a_refresh(Again::Repaired, true).await);
    assert!(signed_in_again_during_a_refresh(Again::Added, true).await);
}
