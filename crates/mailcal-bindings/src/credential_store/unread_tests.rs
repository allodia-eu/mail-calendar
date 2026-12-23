//! Entries of the host's store that a launch could not read: what the core does beside one it was
//! not given, and once a person had the host remove them all.

use super::{
    forget_stored_accounts,
    held_store::{HeldStore, app, app_in},
    late_write_tests::{MAILBOX_ID, mailbox, replacing, rotate},
};
use crate::{
    account_registry::Offer,
    tests::{temp_data_dir, wait_until},
};

/// The entry may be whole, or a newer release's: the host handed it on as an empty document.
#[test]
fn a_sign_in_the_store_refuses_leaves_an_entry_the_launch_could_not_read() {
    let store = HeldStore::new();
    store.put(MAILBOX_ID, "kept");
    let app = app("unread-kept", &store, vec![String::new()]);
    let again = replacing(&app, &mailbox("new"));
    store.refuse_next(1);

    app.keep_registered(&again)
        .expect_err("the store refused it");
    drop(again);

    assert_eq!(store.stored(MAILBOX_ID).as_deref(), Some("kept"));
}

/// A background pass whose core is still open when the person removes the accounts.
#[test]
fn a_core_still_open_brings_back_none_of_the_accounts_that_were_removed() {
    let store = HeldStore::new();
    let dir = temp_data_dir("unread-removed-open");
    let zoom = mailcal_account::ZoomConfig {
        email: "alice@example.org".to_owned(),
        client_id: "zoom-client".to_owned(),
        redirect_uri: "http://127.0.0.1/zoom".to_owned(),
        refresh_token: mailcal_account::Secret::new("z0".to_owned()),
        sign_in_ended: false,
    };
    let configs = vec![mailbox("t0"), zoom.to_toml().unwrap()];
    let pass = app_in(&dir, &store, configs);
    let account = engine_api::AccountId::try_from(MAILBOX_ID).unwrap();
    let sign_in = pass.registry.sign_in(MAILBOX_ID);

    store.remove_everything();
    forget_stored_accounts(dir.to_string_lossy().into_owned());
    let sink = crate::token_sink::token_sink(&pass.credential_store);
    pass.runtime
        .block_on(|| async { sink.refresh_token_rotated(&account, sign_in, "t1").await });

    assert_eq!(store.stored(MAILBOX_ID), None);
    assert!(pass.registry.accounts().zoom().is_empty());
}

/// The store refused a renewed sign-in in a pass that is over, and then could not be read.
#[test]
fn a_refused_sign_in_of_an_account_that_was_removed_is_not_offered_again() {
    let store = HeldStore::new();
    let dir = temp_data_dir("unread-removed-owed");
    let pass = app_in(&dir, &store, vec![mailbox("t0")]);
    store.refuse_next(usize::MAX);
    rotate(&pass, "t0", "t1");
    let released = std::sync::Arc::downgrade(&pass.registry);
    drop(pass);
    assert!(wait_until(std::time::Duration::from_secs(15), || {
        released.strong_count() == 0
    }));
    store.refuse_next(0);

    store.remove_everything();
    forget_stored_accounts(dir.to_string_lossy().into_owned());
    let app = app_in(&dir, &store, Vec::new());
    app.credential_store.store_refused(Offer::NotDeclined);

    assert_eq!(store.stored(MAILBOX_ID), None);
}

/// What was read before the removal is of an account that is gone; one set up again is not.
#[test]
fn an_account_that_was_removed_opens_again_only_once_it_was_stored_again() {
    let store = HeldStore::new();
    let dir = temp_data_dir("unread-removed-again");
    let read = mailbox("t0");
    drop(app_in(&dir, &store, vec![read.clone()]));
    store.remove_everything();
    forget_stored_accounts(dir.to_string_lossy().into_owned());

    let app = app_in(&dir, &store, vec![read]);
    assert!(!app.registry.contains(MAILBOX_ID));

    app.keep_registered(&replacing(&app, &mailbox("new")))
        .expect("stored");
    assert!(app.registry.contains(MAILBOX_ID));
    assert!(store.stored(MAILBOX_ID).is_some());
}
