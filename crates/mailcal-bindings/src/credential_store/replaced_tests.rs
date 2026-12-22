//! What the host's store holds once an account's sign-in was replaced, given up or removed while
//! something else of it was under way.

use std::sync::atomic::Ordering;

use super::{
    held_store::{HeldStore, app},
    late_write_tests::{
        CLOUD, CLOUD_ID, MAILBOX_ID, held_token, mailbox, mailbox_with_calendar, replacing, rotate,
        stored, stored_token,
    },
};
use crate::{
    AccountCapability, LinkSlot, MailcalApp,
    tests::wait_until,
    tests_credential_ordering::{imap::rotating_imap_account, rotating_token_endpoint},
};

const SOON: std::time::Duration = std::time::Duration::from_secs(15);

fn use_calendar(app: &MailcalApp, on: bool) {
    app.set_account_capability(MAILBOX_ID.to_owned(), AccountCapability::Calendar, on)
        .expect("switched");
}

fn link_calendar(app: &MailcalApp) {
    let cloud = Some(CLOUD_ID.to_owned());
    app.set_account_link(MAILBOX_ID.to_owned(), LinkSlot::Calendar, cloud)
        .expect("linked");
}

/// The mailbox keeps its sign-in as its calendar moves, so there is one refresher of it whether
/// or not the move works, and the token it was last given is the one stored.
#[test]
fn a_move_that_keeps_the_sign_in_does_not_store_a_spent_token() {
    // Any refresh token is renewed.
    let (endpoint, refreshes) = rotating_token_endpoint("");
    let (config, id) = rotating_imap_account("moved-calendar", endpoint);
    let mut config = mailcal_account::load_str(&config).unwrap();
    let cloud = mailcal_account::load_str(CLOUD).unwrap();
    config.caldav.clone_from(&cloud.caldav);
    let store = HeldStore::new();
    let app = app(
        "replaced-moved",
        &store,
        vec![config.to_toml().unwrap(), CLOUD.to_owned()],
    );
    assert!(wait_until(SOON, || store.stored(id.as_str()).is_some()));

    app.add_linked_calendar_account(
        id.as_str().to_owned(),
        vec![AccountCapability::Calendar],
        "alice".to_owned(),
        "pw".to_owned(),
    )
    .expect_err("the mail server does not answer");

    let stored = mailcal_account::load_str(&store.stored(id.as_str()).unwrap()).unwrap();
    let last = format!("rotated-{}", refreshes.load(Ordering::SeqCst));
    assert_eq!(stored.oauth.unwrap().refresh_token.expose(), last);
}

/// The person removes an account and adds it again before the removal has reached the store.
#[test]
fn an_account_removed_while_it_is_added_again_stays_erased_when_the_add_fails() {
    let store = HeldStore::new();
    let app = app("replaced-readded", &store, vec![mailbox("t0")]);
    link_nothing(&app);
    assert!(store.stored(MAILBOX_ID).is_some());
    app.registry.remove(MAILBOX_ID);
    let again = replacing(&app, &mailbox("new"));

    app.delete_stored_credential(MAILBOX_ID).expect("erased");
    drop(again);

    assert_eq!(store.stored(MAILBOX_ID), None);
}

/// Has the account stored as it is.
fn link_nothing(app: &MailcalApp) {
    app.store_account(MAILBOX_ID).expect("stored");
}

#[test]
fn an_account_that_could_not_be_added_leaves_nothing_stored() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config, id) = rotating_imap_account("not-added", endpoint);
    let store = HeldStore::new();
    let app = app("replaced-not-added", &store, Vec::new());

    assert!(app.add_account(config).is_err(), "no mail server answers");

    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(store.stored(id.as_str()), None);
}

#[test]
fn a_first_sign_in_that_fails_leaves_the_one_started_after_it() {
    let store = HeldStore::new();
    let app = app("replaced-first-fails", &store, Vec::new());
    let first = replacing(&app, &mailbox("one"));
    let second = replacing(&app, &mailbox("two"));

    drop(first);
    assert_eq!(store.stored(MAILBOX_ID), None);
    app.keep_registered(&second).expect("the second is kept");

    assert_eq!(stored_token(&store), "two");
}

#[test]
fn a_first_sign_in_that_works_is_stored_itself_and_not_the_one_after_it() {
    let store = HeldStore::new();
    let app = app("replaced-first-works", &store, Vec::new());
    let first = replacing(&app, &mailbox("one"));
    let second = replacing(&app, &mailbox("two"));

    app.keep_registered(&first).expect("the first is kept");
    assert_eq!(stored_token(&store), "one");
    drop(second);

    assert_eq!(stored_token(&store), "one");
    assert_eq!(held_token(&app), "one");
}

/// The settings a replacement was built from are those of before its sign-in was exchanged.
#[test]
fn a_replacement_that_works_keeps_the_settings_changed_since_it_was_started() {
    let store = HeldStore::new();
    let app = app(
        "replaced-settings",
        &store,
        vec![mailbox_with_calendar("t0"), CLOUD.to_owned()],
    );
    use_calendar(&app, false);
    let registered = replacing(&app, &mailbox_with_calendar("new"));
    link_calendar(&app);

    app.keep_registered(&registered).expect("kept");

    let stored = stored(&store);
    assert_eq!(stored.oauth.unwrap().refresh_token.expose(), "new");
    let link = stored.shape.links.calendar.expect("the link");
    assert_eq!(link.as_str(), CLOUD_ID);
    let uses = stored.shape.capabilities.expect("the choice");
    assert!(!uses.contains(mailcal_account::Capability::Calendar));
}

#[test]
fn a_setting_changed_while_a_replacement_is_tried_is_stored_at_once() {
    let store = HeldStore::new();
    let app = app(
        "replaced-setting-stored",
        &store,
        vec![mailbox("t0"), CLOUD.to_owned()],
    );
    let _trying = replacing(&app, &mailbox("new"));

    link_calendar(&app);

    let stored = stored(&store);
    assert_eq!(stored.oauth.unwrap().refresh_token.expose(), "t0");
    assert!(stored.shape.links.calendar.is_some());
}

/// A connect that panics unwinds past everything that would have given the replacement up.
#[test]
fn a_replacement_that_panicked_leaves_the_account_as_it_was() {
    let store = HeldStore::new();
    let app = app("replaced-panicked", &store, vec![mailbox("t0")]);
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _trying = replacing(&app, &mailbox("new"));
        panic!("the connect broke");
    }));
    assert!(panicked.is_err());

    rotate(&app, "t0", "t1");

    assert_eq!(held_token(&app), "t1");
    assert_eq!(stored_token(&store), "t1");
}

/// Every way of adding an account ends here, and what it answers is drawn where it was added.
#[test]
fn an_account_removed_while_it_connects_is_not_a_failure_of_the_store() {
    let store = HeldStore::new();
    let app = app("replaced-removed-connecting", &store, Vec::new());
    let registered = replacing(&app, &mailbox("new"));
    app.registry.remove(MAILBOX_ID);

    let kept = app.keep_registered(&registered).expect_err("it is gone");
    let answered = app.abandon_unstorable_account(MAILBOX_ID, mailcal_app::Protocol::Imap, kept);

    assert!(
        matches!(&answered, crate::MailcalError::Config(why) if why.contains("removed")),
        "{answered:?}"
    );
    assert_eq!(store.stored(MAILBOX_ID), None);
}
