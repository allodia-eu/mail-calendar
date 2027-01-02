//! What the host's store holds when two writes of one account overlap, or an answer to an earlier
//! sign-in arrives late: always the newest sign-in with the newest settings, and nothing for an
//! account that has gone. A write is held inside the store and the other change made meanwhile
//! ([`HeldStore::race`]). Every server is a local port nothing listens on.

use std::sync::{Arc, mpsc};

use engine_api::AccountId;

use super::held_store::{HeldStore, app};
use crate::{AccountCapability, LinkSlot, MailcalApp, account_registry::Registered};

pub(crate) const CLOUD: &str = r#"
[caldav]
base_url = "http://127.0.0.1:1/dav"
username = "alice"
password = "pw"
"#;
pub(crate) const CLOUD_ID: &str = "alice@dav:127.0.0.1:1";
pub(crate) const MAILBOX_ID: &str = "alice@example.org@localhost";

/// An IMAP account signed in through its provider, whose stored refresh token is `token`.
pub(crate) fn mailbox(token: &str) -> String {
    format!(
        r#"
[imap]
addr = "127.0.0.1:1"
server_name = "localhost"
username = "alice@example.org"

[oauth]
client_id = "client-abc"
refresh_token = "{token}"
authorize_endpoint = "http://127.0.0.1:1/authorize"
token_endpoint = "http://127.0.0.1:1/token"
redirect_uri = "eu.allodia.mailcal://imap-oauth"
scopes = ["offline_access"]
"#
    )
}

/// [`mailbox`] with a calendar of its own, which can be switched off and leaves no calendar to
/// link.
pub(crate) fn mailbox_with_calendar(token: &str) -> String {
    let own = "[caldav]\nbase_url = \"http://127.0.0.1:1/own\"\nusername = \"alice@example.org\"\n";
    format!("{}\n{own}", mailbox(token))
}

/// The server's answer to a refresh of the sign-in that holds `held`, or that did before it was let
/// go of: its token is now `new`.
pub(crate) fn rotate(app: &MailcalApp, held: &str, new: &str) {
    let sink = crate::token_sink::token_sink(&app.credential_store);
    let id = AccountId::try_from(MAILBOX_ID).unwrap();
    let sign_in = app.registry.sign_in_holding(MAILBOX_ID, held);
    app.runtime
        .block_on(|| async { sink.refresh_token_rotated(&id, sign_in, new).await });
}

/// Registers `config` over the account there is, as a replacement does before it connects.
pub(crate) fn replacing(app: &MailcalApp, config: &str) -> Registered {
    let sink = crate::token_sink::token_sink(&app.credential_store);
    let prepared = crate::boot::StoredConfig::parse(config)
        .and_then(|config| config.prepare(&sink, None))
        .expect("a well-formed config prepares");
    app.registry
        .pre_register(MAILBOX_ID.to_owned(), prepared.opened)
}

pub(super) fn stored(store: &HeldStore) -> mailcal_account::AccountConfig {
    let config = store.stored(MAILBOX_ID).expect("the account is stored");
    mailcal_account::load_str(&config).expect("a valid config")
}

pub(crate) fn stored_token(store: &HeldStore) -> String {
    let grant = stored(store).oauth.expect("a grant");
    grant.refresh_token.expose().to_owned()
}

pub(super) fn held_token(app: &MailcalApp) -> String {
    let (held, ..) = app.registry.imap(MAILBOX_ID).expect("registered");
    let grant = held.oauth.expect("a grant");
    grant.refresh_token.expose().to_owned()
}

#[test]
fn a_link_set_while_the_token_rotates_twice_keeps_the_last_token() {
    let store = HeldStore::new();
    let app = app("late-link", &store, vec![mailbox("t0"), CLOUD.to_owned()]);
    store.race(
        &app,
        MAILBOX_ID,
        || {
            app.set_account_link(
                MAILBOX_ID.to_owned(),
                LinkSlot::Calendar,
                Some(CLOUD_ID.to_owned()),
            )
            .expect("linked");
        },
        vec![
            Box::new(|| rotate(&app, "t0", "t1")),
            Box::new(|| rotate(&app, "t1", "t2")),
        ],
        false,
    );
    assert_eq!(stored_token(&store), "t2");
    let link = stored(&store).shape.links.calendar.expect("the link");
    assert_eq!(link.as_str(), CLOUD_ID);
}

#[test]
fn a_use_switched_while_the_token_rotates_twice_keeps_the_last_token() {
    let store = HeldStore::new();
    let app = app("late-use", &store, vec![mailbox_with_calendar("t0")]);
    store.race(
        &app,
        MAILBOX_ID,
        || {
            app.set_account_capability(MAILBOX_ID.to_owned(), AccountCapability::Calendar, false)
                .expect("switched off");
        },
        vec![
            Box::new(|| rotate(&app, "t0", "t1")),
            Box::new(|| rotate(&app, "t1", "t2")),
        ],
        false,
    );
    assert_eq!(stored_token(&store), "t2");
    let uses = stored(&store).shape.capabilities.expect("the choice");
    assert!(!uses.contains(mailcal_account::Capability::Calendar));
}

/// The rotation stores the choice before it is known to be refused; undoing it has to reach the
/// store too, or the next launch opens the account without a use the person was told it kept.
#[test]
fn a_refused_choice_a_rotation_stored_is_undone_in_the_store_too() {
    let store = HeldStore::new();
    let app = app("late-refused", &store, vec![mailbox_with_calendar("t0")]);
    store.race(
        &app,
        MAILBOX_ID,
        || {
            app.set_account_capability(MAILBOX_ID.to_owned(), AccountCapability::Calendar, false)
                .expect_err("the store refused it");
        },
        vec![Box::new(|| rotate(&app, "t0", "t1"))],
        true,
    );
    assert_eq!(stored_token(&store), "t1");
    let uses = stored(&store).shape.capabilities;
    assert!(uses.is_none_or(|uses| uses.contains(mailcal_account::Capability::Calendar)));
}

#[test]
fn a_new_sign_in_stored_while_its_token_rotates_keeps_the_rotated_one() {
    let store = HeldStore::new();
    let app = app("late-install", &store, vec![mailbox("t0")]);
    let registered = replacing(&app, &mailbox("new"));
    store.race(
        &app,
        MAILBOX_ID,
        || app.keep_registered(&registered).expect("stored"),
        vec![Box::new(|| rotate(&app, "new", "new-1"))],
        false,
    );
    assert_eq!(stored_token(&store), "new-1");
}

#[test]
fn a_rotation_of_the_sign_in_before_changes_nothing() {
    let store = HeldStore::new();
    let app = app("late-old", &store, vec![mailbox("t0")]);
    let registered = replacing(&app, &mailbox("new"));
    app.keep_registered(&registered).expect("stored");

    rotate(&app, "t0", "t1");

    assert_eq!(stored_token(&store), "new");
    assert_eq!(held_token(&app), "new");
}

/// The sign-in there was goes on refreshing while its replacement is tried, and the token it had
/// at the start is spent by the time that fails.
#[test]
fn a_replacement_that_fails_leaves_the_sign_in_before_with_its_last_token() {
    let store = HeldStore::new();
    let app = app("late-rollback", &store, vec![mailbox("t0")]);
    let registered = replacing(&app, &mailbox("new"));
    rotate(&app, "t0", "t1");
    rotate(&app, "new", "new-1");

    drop(registered);

    assert_eq!(held_token(&app), "t1");
    assert_eq!(stored_token(&store), "t1");
}

/// What the person set while the replacement was tried is theirs, whichever sign-in stays.
#[test]
fn a_replacement_that_fails_leaves_the_settings_changed_meanwhile() {
    let store = HeldStore::new();
    let app = app(
        "late-settings",
        &store,
        vec![mailbox("t0"), CLOUD.to_owned()],
    );
    let registered = replacing(&app, &mailbox("new"));
    app.set_account_link(
        MAILBOX_ID.to_owned(),
        LinkSlot::Calendar,
        Some(CLOUD_ID.to_owned()),
    )
    .expect("linked");

    drop(registered);

    assert_eq!(held_token(&app), "t0");
    let stored = stored(&store);
    assert_eq!(stored.oauth.unwrap().refresh_token.expose(), "t0");
    let link = stored.shape.links.calendar.expect("the link");
    assert_eq!(link.as_str(), CLOUD_ID);
}

#[test]
fn a_replacement_the_store_refuses_leaves_the_sign_in_before_stored() {
    let store = HeldStore::new();
    let app = app("late-refused-install", &store, vec![mailbox("t0")]);
    let registered = replacing(&app, &mailbox("new"));
    store.race(
        &app,
        MAILBOX_ID,
        || {
            app.keep_registered(&registered)
                .expect_err("the store refused it");
        },
        vec![Box::new(|| rotate(&app, "new", "new-1"))],
        true,
    );
    assert_eq!(stored_token(&store), "t0");
    assert_eq!(held_token(&app), "t0");
}

#[test]
fn a_rotation_stored_as_its_account_is_removed_does_not_bring_it_back() {
    let store = HeldStore::new();
    let app = app("late-removed", &store, vec![mailbox("t0")]);
    store.race(
        &app,
        MAILBOX_ID,
        || rotate(&app, "t0", "t1"),
        vec![Box::new(|| {
            app.remove_account(MAILBOX_ID.to_owned()).expect("removed");
        })],
        false,
    );
    assert_eq!(store.stored(MAILBOX_ID), None);
}

/// A replacement still being tried when its account is removed has no account to go back to.
#[test]
fn a_replacement_that_fails_does_not_bring_a_removed_account_back() {
    let store = HeldStore::new();
    let app = app("late-removed-rollback", &store, vec![mailbox("t0")]);
    let registered = replacing(&app, &mailbox("new"));
    app.remove_account(MAILBOX_ID.to_owned()).expect("removed");

    drop(registered);

    assert!(!app.registry.contains(MAILBOX_ID));
    assert_eq!(store.stored(MAILBOX_ID), None);
}

/// Linking stores the calendar and then the mailbox, unlinking the mailbox and then the calendar:
/// one that held the account it stored while it waited for the other would never end.
#[test]
fn two_changes_that_store_two_accounts_in_opposite_order_both_finish() {
    let store = HeldStore::new();
    let app = app(
        "late-opposite",
        &store,
        vec![mailbox("t0"), CLOUD.to_owned()],
    );
    let (done, finished) = mpsc::channel();
    let (raced, linked) = (Arc::clone(&store), Arc::clone(&app));
    std::thread::spawn(move || {
        raced.race(
            &linked,
            CLOUD_ID,
            || {
                linked
                    .set_account_link(
                        CLOUD_ID.to_owned(),
                        LinkSlot::Mail,
                        Some(MAILBOX_ID.to_owned()),
                    )
                    .expect("linked");
            },
            vec![Box::new(|| {
                linked.stop_linking(CLOUD_ID, MAILBOX_ID).expect("unlinked");
            })],
            false,
        );
        done.send(()).unwrap();
    });
    finished
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the two never finished");
    for id in [MAILBOX_ID, CLOUD_ID] {
        let held = app.registry.to_store(id).unwrap().unwrap();
        assert!(!held.contains("[links]"), "{held}");
        assert_eq!(store.stored(id), Some(held));
    }
}
