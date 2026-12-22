//! A sign-in that was tried and not kept, and is then tried again from the same config: its server
//! may have renewed the token meanwhile, and takes the one in the config no more.

use std::sync::atomic::Ordering;

use super::{calendar_server, imap, no_accounts_yet, rotating_calendar, single_use_token_endpoint};
use crate::credential_store::held_store::{HeldStore, app};

#[test]
fn adding_again_what_did_not_connect_presents_the_token_it_was_given() {
    let (endpoint, refreshes) = single_use_token_endpoint("original-refresh");
    let (config, _) = imap::rotating_imap_account("given-up", endpoint);
    let (app, _) = no_accounts_yet("given-up-add");

    for attempt in 1..=3 {
        let added = app.add_account(config.clone());
        assert!(added.is_err(), "nothing is listening on the mail host");
        assert_eq!(refreshes.load(Ordering::SeqCst), attempt);
    }
}

#[test]
fn adding_again_what_could_not_be_stored_stores_the_token_given_last() {
    let (endpoint, _) = single_use_token_endpoint("original-refresh");
    let (config, id) = rotating_calendar(&calendar_server(), endpoint);
    let store = HeldStore::new();
    let app = app("given-up-store", &store, Vec::new());
    store.refuse_next(1);
    assert!(app.add_account(config.clone()).is_err());
    assert_eq!(store.stored(id.as_str()), None);

    app.add_account(config).expect("added");

    let stored = store.stored(id.as_str()).expect("stored");
    let grant = mailcal_account::load_str(&stored).unwrap().oauth.unwrap();
    // The server asks for credentials once, so the second attempt renews nothing.
    assert_eq!(grant.refresh_token.expose(), "rotated-1");
    let held = &app.registry.accounts().entries().given_up;
    assert!(held.is_empty(), "the token is still held apart");
}

#[test]
fn updating_an_account_again_presents_the_token_it_was_given() {
    let (endpoint, refreshes) = single_use_token_endpoint("original-refresh");
    let (config, id) = imap::rotating_imap_account("given-up-update", endpoint);
    let mut existing = mailcal_account::load_str(&config).unwrap();
    existing.oauth = None;
    existing.imap.as_mut().unwrap().password = Some(mailcal_account::Secret::new("p".to_owned()));
    let store = HeldStore::new();
    let app = app("given-up-update", &store, vec![existing.to_toml().unwrap()]);

    for attempt in 1..=2 {
        let updated = app.use_credential_from(id.as_str().to_owned(), config.clone(), None);
        assert!(updated.is_err(), "nothing is listening on the mail host");
        assert_eq!(refreshes.load(Ordering::SeqCst), attempt);
    }

    app.remove_account(id.as_str().to_owned()).expect("removed");
    assert!(app.registry.accounts().entries().given_up.is_empty());
}
