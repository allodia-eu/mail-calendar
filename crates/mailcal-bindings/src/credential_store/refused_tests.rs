//! A renewed sign-in the host's store refused: it is stored as soon as the store takes it, without
//! anything else happening to the account.

use std::time::Duration;

use super::{
    CredentialStoreError,
    held_store::{HeldStore, app},
    late_write_tests::{MAILBOX_ID, mailbox, replacing, rotate, stored_token},
};
use crate::tests::wait_until;

const SOON: Duration = Duration::from_secs(15);

fn token_stored_is(store: &HeldStore, token: &str) -> bool {
    store.stored(MAILBOX_ID).is_some() && stored_token(store) == token
}

#[test]
fn a_refused_token_is_stored_by_itself_once_the_store_takes_it() {
    let store = HeldStore::new();
    let app = app("refused-retried", &store, vec![mailbox("t0")]);
    let clock = &app.credential_store.clock;
    let waited = |seconds: &[u64]| {
        wait_until(SOON, || {
            clock.asked()
                == seconds
                    .iter()
                    .copied()
                    .map(Duration::from_secs)
                    .collect::<Vec<_>>()
        })
    };
    store.refuse_next(4);

    rotate(&app, "t0", "t1");
    assert!(waited(&[1]));
    clock.end_a_wait();
    assert!(waited(&[1, 2]));
    clock.end_a_wait();
    assert!(waited(&[1, 2, 4]));
    // Another refusal starts them again.
    rotate(&app, "t1", "t2");
    assert!(waited(&[1, 2, 4, 1]));
    assert_eq!(store.stored(MAILBOX_ID), None);
    clock.end_a_wait();

    assert!(wait_until(SOON, || token_stored_is(&store, "t2")));
    assert_nothing_to_store(&app);
}

/// A host whose code throws what the port does not declare has refused the write, and no more.
#[test]
fn an_undeclared_error_of_the_host_is_a_refusal() {
    use uniffi::{LiftReturn, UnexpectedUniFFICallbackError};

    let thrown = UnexpectedUniFFICallbackError::new("NullPointerException: secret");
    let answer: Result<(), CredentialStoreError> =
        LiftReturn::<crate::UniFfiTag>::handle_callback_unexpected_error(thrown);
    let refusal = answer.expect_err("nothing was stored").to_string();
    assert!(!refusal.contains("secret"), "{refusal}");
}

/// A background pass's core is released when the pass ends, long before any wait is over.
#[test]
fn a_core_that_is_released_tries_once_more() {
    let store = HeldStore::new();
    let app = app("refused-released", &store, vec![mailbox("t0")]);
    store.refuse_next(1);
    rotate(&app, "t0", "t1");

    // The core goes with the last task that still uses it, and with it the attempts of its own.
    let released = std::sync::Arc::downgrade(&app.registry);
    drop(app);

    assert!(wait_until(SOON, || released.strong_count() == 0));
    assert!(token_stored_is(&store, "t1"));
}

#[test]
fn a_background_pass_tries_once_more_when_it_ends() {
    let store = HeldStore::new();
    let app = app("refused-pass", &store, vec![mailbox("t0")]);
    store.refuse_next(1);
    rotate(&app, "t0", "t1");

    let _ = app.run_background_sync(1);

    assert!(token_stored_is(&store, "t1"));
}

#[test]
fn the_token_offered_again_is_the_last_one() {
    let store = HeldStore::new();
    let app = app("refused-newer", &store, vec![mailbox("t0")]);
    store.refuse_next(2);
    rotate(&app, "t0", "t1");
    rotate(&app, "t1", "t2");

    app.credential_store.store_refused();

    assert_eq!(stored_token(&store), "t2");
    assert_nothing_to_store(&app);
}

/// The store recovers before the wait is over, and another write is what reaches it first.
#[test]
fn a_write_that_is_taken_ends_the_attempts() {
    let store = HeldStore::new();
    let app = app("refused-taken", &store, vec![mailbox("t0")]);
    store.refuse_next(1);
    rotate(&app, "t0", "t1");

    app.store_account(MAILBOX_ID).expect("stored");

    assert_eq!(stored_token(&store), "t1");
    assert_nothing_to_store(&app);
}

#[test]
fn an_account_signed_in_again_is_not_stored_with_the_token_before() {
    let store = HeldStore::new();
    let app = app("refused-replaced", &store, vec![mailbox("t0")]);
    store.refuse_next(1);
    rotate(&app, "t0", "t1");

    app.keep_registered(&replacing(&app, &mailbox("new")))
        .expect("stored");

    app.credential_store.store_refused();
    assert_eq!(stored_token(&store), "new");
    assert_nothing_to_store(&app);
}

/// Whether or not the store erases it: writing it again would bring it back for certain.
#[test]
fn a_removed_account_is_not_offered_again() {
    for refuses_the_erase in [false, true] {
        let store = HeldStore::new();
        let app = app("refused-removed", &store, vec![mailbox("t0")]);
        store.refuse_next(1);
        rotate(&app, "t0", "t1");
        store.refuse_next(usize::from(refuses_the_erase));

        let removed = app.remove_account(MAILBOX_ID.to_owned());

        assert_eq!(removed.is_err(), refuses_the_erase);
        app.credential_store.store_refused();
        assert_eq!(store.stored(MAILBOX_ID), None);
        assert_nothing_to_store(&app);
    }
}

/// What decides whether a refusal is logged.
#[test]
fn a_store_that_goes_on_refusing_is_reported_once() {
    let store = HeldStore::new();
    let app = app("refused-once", &store, vec![mailbox("t0")]);
    let reported = || app.credential_store.refused_before(MAILBOX_ID);
    store.refuse_next(3);
    rotate(&app, "t0", "t1");
    assert!(!reported());

    app.credential_store.store_refused();
    rotate(&app, "t1", "t2");
    assert!(reported());

    app.credential_store.store_refused();
    store.refuse_next(1);
    rotate(&app, "t2", "t3");
    assert!(!reported(), "the store had taken it in between");
}

fn assert_nothing_to_store(app: &crate::MailcalApp) {
    let documents = app.registry.accounts().documents();
    assert_eq!(documents.every_refused(), Vec::<String>::new());
}
