//! The last attempt to store a sign-in as the app closes, and what a person declined.

use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use super::{
    LONGEST_WAIT,
    held_store::{HeldStore, app},
    late_write_tests::{CLOUD, CLOUD_ID, MAILBOX_ID, mailbox, replacing, rotate, stored_token},
};
use crate::{MailcalApp, account_registry::Offer, tests::wait_until};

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

/// The first save of a renewed sign-in has not come back: nothing has refused it yet.
#[test]
fn closing_waits_for_a_sign_in_that_is_being_stored() {
    let store = HeldStore::new();
    let app = app("closing-first-save", &store, vec![mailbox("t0")]);
    store.arm(MAILBOX_ID);
    std::thread::scope(|scope| {
        let renewal = scope.spawn(|| rotate(&app, "t0", "t1"));
        assert!(wait_until(SOON, || store.holds_a_write()));

        let unsaved = !app
            .credential_store
            .store_refused_within(Offer::Everything, BRIEF);
        assert!(store.holds_a_write(), "the write is still held");

        // Refused in the end, while somebody waits: it is offered once more.
        let closing = scope.spawn(|| app.store_unsaved_sign_ins());
        std::thread::sleep(BRIEF);
        store.release(true);
        assert!(closing.join().unwrap(), "it was not offered again");
        renewal.join().unwrap();
        assert!(unsaved, "what is being stored counted as stored");
    });
    assert_eq!(stored_token(&store), "t1");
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

    assert!(
        !app.credential_store
            .store_refused_within(Offer::Everything, BRIEF)
    );
    assert!(wait_until(SOON, || store.holds_a_write()));
    assert!(
        !app.credential_store
            .store_refused_within(Offer::Everything, BRIEF)
    );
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

/// A renewal whose save hangs, and another that waits for its turn, both on the core's runtime.
#[test]
fn a_store_that_hangs_in_a_task_of_the_core_holds_up_its_end_no_longer_than_that() {
    let store = HeldStore::new();
    let app = app("closing-task-hangs", &store, vec![mailbox("t0")]);
    store.arm(MAILBOX_ID);
    renew_in_a_task(&app, "t1");
    assert!(wait_until(SOON, || store.holds_a_write()));
    renew_in_a_task(&app, "t2");
    let accounts = app.registry.accounts();
    assert!(wait_until(SOON, || accounts.waited(MAILBOX_ID) == 1));

    let ended = time_to_end(app);

    assert!(store.holds_a_write(), "the store answered in time");
    store.release(false);
    assert!(ended < LONGEST_WAIT + SLACK, "it took {ended:?}");
}

/// Closing the app waited as long as anybody does; releasing the core follows it on that thread.
#[test]
fn the_end_of_a_core_does_not_wait_again_for_a_store_that_was_given_up_on() {
    let store = HeldStore::new();
    let app = app("closing-given-up", &store, vec![mailbox("t0")]);
    store.arm(MAILBOX_ID);
    renew_in_a_task(&app, "t1");
    assert!(wait_until(SOON, || store.holds_a_write()));
    assert!(
        !app.credential_store
            .store_refused_within(Offer::Everything, BRIEF)
    );

    let ended = time_to_end(app);

    assert!(store.holds_a_write(), "the store answered in time");
    store.release(false);
    assert!(ended < SLACK, "it took {ended:?}");
}

/// How much longer than its bound a wait may be measured on a busy machine.
const SLACK: Duration = Duration::from_millis(1500);

/// The server's answer to a refresh, as the core hears of it: in a task on its own runtime.
fn renew_in_a_task(app: &MailcalApp, new: &'static str) {
    let sink = crate::token_sink::token_sink(&app.credential_store);
    let id = engine_api::AccountId::try_from(MAILBOX_ID).unwrap();
    let sign_in = app.registry.sign_in(MAILBOX_ID);
    app.runtime
        .spawn(async move { sink.refresh_token_rotated(&id, sign_in, new).await });
}

/// How long the core takes to end once nobody else has it. The dial of the launch does until it has
/// failed, and Windows answers a connection nothing listens for only after two seconds.
fn time_to_end(app: Arc<MailcalApp>) -> Duration {
    assert!(wait_until(SOON, || Arc::strong_count(&app) == 1));
    let started = Instant::now();
    let app = Arc::into_inner(app).expect("nobody else has the core");
    let (ended, end) = mpsc::channel();
    std::thread::spawn(move || {
        drop(app);
        let _ = ended.send(());
    });
    let _ = end.recv_timeout(SOON);
    started.elapsed()
}

#[test]
fn what_a_person_declined_is_offered_once_more_as_the_app_closes_and_by_nothing_else_soon() {
    let store = HeldStore::new();
    let app = app("declined", &store, vec![mailbox("t0")]);
    let owed = || {
        app.registry
            .accounts()
            .documents()
            .every_refused(Offer::Everything)
    };
    store.decline_next(2);
    rotate(&app, "t0", "t1");
    let asked = store.writes();
    assert_eq!(owed(), [MAILBOX_ID]);

    app.credential_store.store_refused(Offer::NotDeclined);
    assert_eq!(store.writes(), asked, "the person was asked again at once");

    assert!(!app.store_unsaved_sign_ins(), "it was declined again");
    assert_eq!(store.writes(), asked + 1);
    assert!(app.store_unsaved_sign_ins(), "it was not offered");
    assert_eq!(stored_token(&store), "t1");
    assert!(owed().is_empty());
}

#[test]
fn the_end_of_a_core_asks_nobody_again() {
    let store = HeldStore::new();
    let app = app("declined-released", &store, vec![mailbox("t0")]);
    store.decline_next(1);
    rotate(&app, "t0", "t1");
    let asked = store.writes();

    drop(app);

    assert_eq!(store.writes(), asked);
}

/// The store was locked at first, and asked a person the second time.
#[test]
fn what_a_person_declined_is_offered_again_after_the_longest_wait() {
    let store = HeldStore::new();
    let app = app("declined-later", &store, vec![mailbox("t0")]);
    let clock = &app.credential_store.clock;
    store.refuse_next(1);
    rotate(&app, "t0", "t1");
    assert!(wait_until(SOON, || clock.asked().len() == 1));
    store.decline_next(1);
    clock.end_a_wait();
    assert!(wait_until(SOON, || clock.asked().len() == 2));
    assert_eq!(
        clock.asked(),
        [Duration::from_secs(1), Duration::from_mins(5)]
    );

    clock.end_a_wait();

    assert!(wait_until(SOON, || store.stored(MAILBOX_ID).is_some()));
    assert_eq!(stored_token(&store), "t1");
}

/// The timer asks once more and no oftener; a new token is a new document, and is asked about anew.
#[test]
fn what_a_person_declined_twice_is_offered_with_the_next_write_and_by_no_timer() {
    let store = HeldStore::new();
    let app = app("declined-twice", &store, vec![mailbox("t0")]);
    let clock = &app.credential_store.clock;
    let five_minutes = Duration::from_mins(5);
    store.decline_next(2);
    rotate(&app, "t0", "t1");
    let asked = store.writes();
    clock.end_a_wait();
    assert!(wait_until(SOON, || store.writes() == asked + 1));

    // Had the timer gone on, there would be another wait before the next one.
    store.decline_next(1);
    rotate(&app, "t1", "t2");
    assert!(wait_until(SOON, || clock.asked().len() == 2));
    assert_eq!(clock.asked(), [five_minutes; 2]);
    clock.end_a_wait();

    assert!(wait_until(SOON, || store.stored(MAILBOX_ID).is_some()));
    assert_eq!(stored_token(&store), "t2");
}

/// A phone's app is left and come back to: the closing call is not the timer's one offer.
#[test]
fn what_was_declined_as_the_app_was_left_is_still_offered_by_the_timer() {
    let store = HeldStore::new();
    let app = app("declined-left", &store, vec![mailbox("t0")]);
    store.decline_next(2);
    rotate(&app, "t0", "t1");
    assert!(!app.store_unsaved_sign_ins());

    app.credential_store.store_refused(Offer::OnceMore);

    assert_eq!(stored_token(&store), "t1");
}

#[test]
fn a_person_is_asked_about_one_declined_account_at_a_time() {
    let store = HeldStore::new();
    let configs = vec![mailbox("t0"), CLOUD.to_owned()];
    let app = app("declined-both", &store, configs);
    store.decline_next(9);
    rotate(&app, "t0", "t1");
    app.store_account(CLOUD_ID).expect_err("declined");
    let asked = store.writes();
    let round = || app.credential_store.store_refused(Offer::OnceMore);

    round();
    assert_eq!(store.writes(), asked + 1, "both were asked about at once");
    round();
    assert_eq!(store.writes(), asked + 2, "the other was not asked about");
    round();
    assert_eq!(store.writes(), asked + 2, "one was asked about again");

    assert!(!app.store_unsaved_sign_ins());
    assert_eq!(store.writes(), asked + 3, "closing asked about both");

    // One that is granted opens the store for the other.
    store.decline_next(0);
    assert!(app.store_unsaved_sign_ins());
    assert!(store.stored(CLOUD_ID).is_some());
    assert_eq!(stored_token(&store), "t1");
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
