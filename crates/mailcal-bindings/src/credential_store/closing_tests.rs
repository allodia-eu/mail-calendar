//! The last attempt to store a sign-in as the app closes, and what a person declined.

use std::time::Duration;

use super::{
    held_store::{HeldStore, app},
    late_write_tests::{MAILBOX_ID, mailbox, replacing, rotate, stored_token},
};
use crate::tests::wait_until;

const SOON: Duration = Duration::from_secs(15);
/// Long enough to be a wait and no more: each of these ends with the write still held.
const BRIEF: Duration = Duration::from_millis(50);

#[test]
fn closing_stores_a_sign_in_the_store_had_refused() {
    let store = HeldStore::new();
    let app = app("closing-owed", &store, vec![mailbox("t0")]);
    store.refuse_next(2);
    rotate(&app, "t0", "t1");

    assert!(!app.store_unsaved_sign_ins(), "it was refused once more");
    assert!(app.store_unsaved_sign_ins());

    assert_eq!(stored_token(&store), "t1");
}

#[test]
fn closing_with_nothing_unsaved_asks_nothing_of_the_store() {
    let store = HeldStore::new();
    let app = app("closing-nothing", &store, vec![mailbox("t0")]);
    rotate(&app, "t0", "t1");
    let before = store.writes();

    assert!(app.store_unsaved_sign_ins());
    assert_eq!(store.writes(), before);
}

/// The store does not answer. The host is let go all the same, twice, and so is the core.
#[test]
fn a_store_that_does_not_answer_holds_up_neither_closing_nor_the_end_of_the_core() {
    let store = HeldStore::new();
    let app = app("closing-hangs", &store, vec![mailbox("t0")]);
    store.refuse_next(1);
    rotate(&app, "t0", "t1");
    store.arm(MAILBOX_ID);
    let before = store.writes();

    assert!(!app.credential_store.store_refused_within(BRIEF));
    assert!(wait_until(SOON, || store.holds_a_write()));
    assert!(!app.credential_store.store_refused_within(BRIEF));
    assert_eq!(store.writes(), before + 1, "a second one was started");
    drop(app);
    assert!(store.holds_a_write(), "the end of the core waited for it");

    store.release(false);
    assert!(wait_until(SOON, || store.stored(MAILBOX_ID).is_some()));
    assert_eq!(stored_token(&store), "t1");
}

/// The attempt the timer makes is the one that hangs.
#[test]
fn an_attempt_of_the_core_itself_that_hangs_holds_up_no_end_of_it() {
    let store = HeldStore::new();
    let app = app("closing-timer-hangs", &store, vec![mailbox("t0")]);
    store.refuse_next(1);
    rotate(&app, "t0", "t1");
    store.arm(MAILBOX_ID);
    app.credential_store.clock.end_a_wait();
    assert!(wait_until(SOON, || store.holds_a_write()));

    drop(app);

    assert!(store.holds_a_write(), "the end of the core waited for it");
    store.release(false);
}

#[test]
fn what_a_person_declined_is_stored_with_the_next_change_and_not_before() {
    let store = HeldStore::new();
    let app = app("declined", &store, vec![mailbox("t0")]);
    let owed = || app.registry.accounts().documents().every_refused();
    store.decline_next(1);
    rotate(&app, "t0", "t1");
    let asked = store.writes();
    assert_eq!(owed(), [MAILBOX_ID]);

    assert!(!app.store_unsaved_sign_ins(), "it is still unsaved");
    app.credential_store.store_refused();
    assert_eq!(store.writes(), asked, "the person was asked again");

    rotate(&app, "t1", "t2");
    assert_eq!(stored_token(&store), "t2");
    assert!(owed().is_empty());
}

/// The store was locked at first, and asked a person the second time.
#[test]
fn an_attempt_a_person_declines_is_the_last_one() {
    let store = HeldStore::new();
    let app = app("declined-later", &store, vec![mailbox("t0")]);
    let clock = &app.credential_store.clock;
    store.refuse_next(1);
    rotate(&app, "t0", "t1");
    assert!(wait_until(SOON, || clock.asked().len() == 1));
    store.decline_next(1);
    let asked = store.writes();
    clock.end_a_wait();
    assert!(wait_until(SOON, || store.writes() == asked + 1));

    // A refusal that is no person's starts the waits again, from the first one: had the timer
    // gone on after the one before, there would be a longer wait in between.
    store.refuse_next(1);
    rotate(&app, "t1", "t2");
    assert!(wait_until(SOON, || clock.asked().len() == 2));
    assert_eq!(clock.asked(), [Duration::from_secs(1); 2]);
}

/// Putting back what there was would ask at once what the person just declined.
#[test]
fn a_new_sign_in_a_person_declined_asks_them_once() {
    let store = HeldStore::new();
    let app = app("declined-new", &store, vec![mailbox("t0")]);
    app.store_account(MAILBOX_ID).expect("stored");
    let again = replacing(&app, &mailbox("new"));
    let asked = store.writes();
    store.decline_next(1);

    app.keep_registered(&again).expect_err("declined");

    assert_eq!(store.writes(), asked + 1);
    assert_eq!(stored_token(&store), "t0");
}
