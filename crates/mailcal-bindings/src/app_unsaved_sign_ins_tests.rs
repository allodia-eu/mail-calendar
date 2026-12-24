//! A sign-in a person declined to have stored: the notice that says so, when it goes, and its
//! Retry.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use crate::{
    Intent, MailcalApp, Notice, NoticeAction, NoticeIntent, NoticeKind, NoticeScreens,
    NoticeSeverity,
    account_registry::Offer,
    credential_store::{
        held_store::{HeldStore, app},
        late_write_tests::{
            CLOUD, CLOUD_ID, MAILBOX_ID, mailbox, mailbox_with_calendar, replacing, rotate,
            stored_token,
        },
    },
    tests::wait_until,
};

const SOON: Duration = Duration::from_secs(15);

/// The notices about sign-ins that are not saved, in the core's order.
fn unsaved(app: &MailcalApp) -> Vec<Notice> {
    let mut notices = app.notices().notices;
    notices.retain(|notice| notice.title.key.ends_with("_not_saved"));
    notices
}

fn only(app: &MailcalApp) -> Notice {
    let mut notices = unsaved(app);
    assert_eq!(notices.len(), 1, "{notices:?}");
    notices.remove(0)
}

fn retry(app: &MailcalApp, notice: &Notice) {
    app.dispatch(Intent::Notices {
        intent: NoticeIntent::Retry {
            id: notice.id.clone(),
        },
    });
}

/// The app whose renewed sign-in a person has just declined to have stored.
fn declined(name: &str, store: &Arc<HeldStore>) -> Arc<MailcalApp> {
    let app = app(name, store, vec![mailbox("t0")]);
    store.decline_next(1);
    rotate(&app, "t0", "t1");
    app
}

#[test]
fn a_declined_sign_in_is_a_notice_from_the_first_time() {
    let store = HeldStore::new();
    let app = declined("unsaved-raised", &store);

    let notice = only(&app);
    assert_eq!(notice.account.as_deref(), Some(MAILBOX_ID));
    assert_eq!(notice.title.key, "notice_sign_in_not_saved");
    let NoticeKind::SignInNotSaved { address } = &notice.kind else {
        unreachable!("only() has no other");
    };
    assert_eq!(notice.title.args["address"], *address);
    assert!(address.contains('@') && address != MAILBOX_ID, "{address}");
    assert_eq!(
        notice.mark.map(|mark| mark.key).as_deref(),
        Some("notice_mark_sign_in_not_saved")
    );
    assert_eq!(notice.severity, NoticeSeverity::Degraded);
    assert_eq!(notice.screens, NoticeScreens::Everywhere);
    assert_eq!(notice.action, Some(NoticeAction::Retry));
    assert!(!notice.dismissible && !notice.running && !notice.remedy_failed);
}

/// The core goes on offering these by itself, and nobody is asked anything.
#[test]
fn a_store_that_refuses_by_itself_raises_no_notice() {
    let store = HeldStore::new();
    let app = app("unsaved-refused", &store, vec![mailbox("t0")]);
    store.refuse_next(2);
    rotate(&app, "t0", "t1");
    app.credential_store.store_refused(Offer::NotDeclined);
    assert!(unsaved(&app).is_empty());

    // Once a person has declined it, a refusal that is nobody's stores it no more than theirs did.
    store.decline_next(1);
    rotate(&app, "t1", "t2");
    let raised = only(&app);
    store.refuse_next(1);
    rotate(&app, "t2", "t3");
    assert_eq!(only(&app).id, raised.id);
}

#[test]
fn the_notice_goes_with_whichever_save_lands() {
    let by_itself: fn(&MailcalApp) = |app| app.credential_store.store_refused(Offer::OnceMore);
    let next_write: fn(&MailcalApp) = |app| rotate(app, "t1", "t2");
    let closing: fn(&MailcalApp) = |app| assert!(app.store_unsaved_sign_ins());
    let signed_in_again: fn(&MailcalApp) = |app| {
        app.keep_registered(&replacing(app, &mailbox("new")))
            .expect("stored");
    };
    for save in [by_itself, next_write, closing, signed_in_again] {
        let store = HeldStore::new();
        let app = declined("unsaved-lands", &store);
        only(&app);
        save(&app);
        assert!(unsaved(&app).is_empty());
    }
}

/// Whether or not the store erases it: nobody has that account any more.
#[test]
fn the_notice_goes_with_the_account() {
    for declines_the_erase in [false, true] {
        let store = HeldStore::new();
        let app = declined("unsaved-removed", &store);
        only(&app);
        store.decline_next(usize::from(declines_the_erase));

        let removed = app.remove_account(MAILBOX_ID.to_owned());

        assert_eq!(removed.is_err(), declines_the_erase);
        assert!(unsaved(&app).is_empty());
    }
}

/// Its own notice asks for a new sign-in, which is the one to store.
#[test]
fn a_sign_in_the_server_refuses_is_not_offered_to_be_saved() {
    let store = HeldStore::new();
    let app = app("unsaved-expired", &store, vec![CLOUD.to_owned()]);
    store.decline_next(1);
    app.store_account(CLOUD_ID).expect_err("declined");
    only(&app);

    let id = engine_api::AccountId::try_from(CLOUD_ID).unwrap();
    app.app.note_signin_expired(&id);

    assert!(unsaved(&app).is_empty());
}

#[test]
fn a_retry_offers_the_sign_in_again_at_once() {
    let store = HeldStore::new();
    let app = declined("unsaved-retry", &store);
    let asked = store.writes();

    retry(&app, &only(&app));

    assert!(wait_until(SOON, || unsaved(&app).is_empty()));
    assert_eq!(store.writes(), asked + 1);
    assert_eq!(stored_token(&store), "t1");
}

/// Also after the one time the core asks by itself: that is when nothing else asks any more.
#[test]
fn a_retry_that_is_declined_says_so_and_can_be_made_again() {
    let store = HeldStore::new();
    let app = declined("unsaved-retry-declined", &store);
    store.decline_next(2);
    app.credential_store.store_refused(Offer::OnceMore);
    assert!(!only(&app).remedy_failed, "nobody pressed anything");

    retry(&app, &only(&app));
    assert!(wait_until(SOON, || only(&app).remedy_failed));

    retry(&app, &only(&app));
    assert!(wait_until(SOON, || unsaved(&app).is_empty()));
    assert_eq!(stored_token(&store), "t1");
}

/// The store may be asking the person all the while, and a second press would ask them twice.
#[test]
fn a_retry_runs_once_while_the_store_is_being_offered_it() {
    let store = HeldStore::new();
    let app = declined("unsaved-retry-twice", &store);
    store.arm(MAILBOX_ID);
    let notice = only(&app);

    retry(&app, &notice);
    assert!(only(&app).running, "it is held from the press on");
    assert!(wait_until(SOON, || store.holds_a_write()));
    let asked = store.writes();
    // A dial that ends meanwhile is not what the person waits for.
    app.settle_notice_retries();
    assert!(!only(&app).remedy_failed);
    retry(&app, &notice);
    app.credential_store.store_refused(Offer::Everything);
    assert_eq!(store.writes(), asked);

    store.release(true);
    assert!(wait_until(SOON, || only(&app).remedy_failed));
    assert!(!only(&app).running);
    assert_eq!(store.writes(), asked);
}

#[test]
fn a_retry_offers_its_own_account_and_no_other() {
    let store = HeldStore::new();
    let configs = vec![mailbox("t0"), CLOUD.to_owned()];
    let app = app("unsaved-two", &store, configs);
    store.decline_next(2);
    rotate(&app, "t0", "t1");
    app.store_account(CLOUD_ID).expect_err("declined");
    let notices = unsaved(&app);
    assert_eq!(notices.len(), 2);
    let cloud = notices
        .iter()
        .find(|notice| notice.account.as_deref() == Some(CLOUD_ID))
        .expect("one of its own");

    retry(&app, cloud);

    assert!(wait_until(SOON, || store.stored(CLOUD_ID).is_some()));
    assert!(wait_until(SOON, || unsaved(&app).len() == 1));
    assert_eq!(only(&app).account.as_deref(), Some(MAILBOX_ID));
    assert_eq!(store.stored(MAILBOX_ID), None);
}

/// The timer's round goes on while the person answers a Retry, and a second question would come on
/// top of that one, or right after it.
#[test]
fn nobody_is_asked_about_another_sign_in_while_a_retry_asks() {
    let store = HeldStore::new();
    let configs = vec![mailbox("t0"), CLOUD.to_owned()];
    // Each of the two in turn, since a round takes them in one order.
    for (retried, other) in [(CLOUD_ID, MAILBOX_ID), (MAILBOX_ID, CLOUD_ID)] {
        let app = app("unsaved-round", &store, configs.clone());
        store.decline_next(2);
        rotate(&app, "t0", "t1");
        app.store_account(CLOUD_ID).expect_err("declined");
        store.arm(retried);
        let ended = Arc::new(AtomicBool::new(false));
        let retry_ended = Arc::clone(&ended);
        app.credential_store
            .offer_now(retried, move || retry_ended.store(true, Ordering::Relaxed));
        assert!(wait_until(SOON, || store.holds_a_write()));
        let asked = store.writes();

        app.credential_store.store_refused(Offer::OnceMore);

        assert_eq!(store.writes(), asked, "{other} was asked about");
        store.release(false);
        // The retry stops being under way after its notice goes, and a round that meets it under
        // way leaves the other sign-in for the next one.
        assert!(wait_until(SOON, || ended.load(Ordering::Relaxed)));
        assert_eq!(unsaved(&app).len(), 1);
        // Its one time is still to come.
        app.credential_store.store_refused(Offer::OnceMore);
        assert!(unsaved(&app).is_empty(), "{other} was forgotten");
    }
}

/// A renewed token is stored whatever stands, and its question may be open when the person presses.
#[test]
fn a_retry_does_nothing_while_an_ordinary_write_asks() {
    let store = HeldStore::new();
    let app = declined("unsaved-write-asks", &store);
    store.arm(MAILBOX_ID);
    std::thread::scope(|scope| {
        let write = scope.spawn(|| rotate(&app, "t1", "t2"));
        assert!(wait_until(SOON, || store.holds_a_write()));
        let asked = store.writes();
        let notice = only(&app);
        assert!(notice.running, "the store is being offered it");

        retry(&app, &notice);
        store.decline_next(1);
        store.release(true);
        write.join().unwrap();

        assert_eq!(store.writes(), asked, "a second question was waiting");
        let notice = only(&app);
        assert!(!notice.running && !notice.remedy_failed);
    });
}

/// Whether the store took the document or not, the account is gone after it.
#[test]
fn an_account_removed_while_its_retry_runs_stays_removed() {
    for refuses in [false, true] {
        let store = HeldStore::new();
        let app = declined("unsaved-retry-removed", &store);
        store.arm(MAILBOX_ID);
        retry(&app, &only(&app));
        assert!(wait_until(SOON, || store.holds_a_write()));
        let accounts = app.registry.accounts();
        let waited = accounts.waited(MAILBOX_ID);
        std::thread::scope(|scope| {
            let removal = scope.spawn(|| app.remove_account(MAILBOX_ID.to_owned()));
            assert!(wait_until(SOON, || accounts.waited(MAILBOX_ID) > waited));
            store.release(refuses);
            removal.join().unwrap().expect("removed");
        });

        assert!(unsaved(&app).is_empty());
        assert!(app.store_unsaved_sign_ins());
        assert_eq!(store.stored(MAILBOX_ID), None);
    }
}

/// The app at a launch, over a store that holds `mailbox` and [`CLOUD`] as the app writes them.
fn launched(name: &str, store: &Arc<HeldStore>, mailbox: String) -> Arc<MailcalApp> {
    let configs = vec![mailbox, CLOUD.to_owned()];
    let earlier = app(name, store, configs);
    let written = [MAILBOX_ID, CLOUD_ID].map(|id| {
        let document = earlier.registry.to_store(id).unwrap().unwrap();
        store.put(id, &document);
        document
    });
    app(&format!("{name}-again"), store, written.to_vec())
}

/// What was declined is no sign-in then: the password is stored, and nobody has to give it again.
#[test]
fn a_declined_change_that_is_no_sign_in_is_not_called_one() {
    let store = HeldStore::new();
    let app = launched("unsaved-link", &store, mailbox("t0"));
    app.set_account_link(
        CLOUD_ID.to_owned(),
        crate::LinkSlot::Mail,
        Some(MAILBOX_ID.to_owned()),
    )
    .expect("linked");
    store.decline_next(1);
    app.clear_links_to(MAILBOX_ID);

    let notice = only(&app);
    assert_eq!(notice.account.as_deref(), Some(CLOUD_ID));
    assert!(matches!(
        notice.kind,
        NoticeKind::AccountChangesNotSaved { .. }
    ));
    assert_eq!(notice.title.key, "notice_account_changes_not_saved");
    assert_eq!(notice.action, Some(NoticeAction::Retry));
    assert_eq!(
        notice.mark.as_ref().map(|mark| mark.key.as_str()),
        Some("notice_mark_account_changes_not_saved")
    );
    retry(&app, &notice);
    assert!(wait_until(SOON, || unsaved(&app).is_empty()));
    let held = app.registry.to_store(CLOUD_ID).unwrap().unwrap();
    assert_eq!(store.stored(CLOUD_ID), Some(held));
}

/// It is one notice, which says what losing the document costs by then.
#[test]
fn a_token_renewed_after_a_declined_change_makes_it_a_sign_in() {
    let store = HeldStore::new();
    let app = launched("unsaved-link-token", &store, mailbox("t0"));
    store.decline_next(2);
    app.set_account_link(
        MAILBOX_ID.to_owned(),
        crate::LinkSlot::Calendar,
        Some(CLOUD_ID.to_owned()),
    )
    .expect_err("declined");
    let changes = only(&app);
    assert!(matches!(
        changes.kind,
        NoticeKind::AccountChangesNotSaved { .. }
    ));

    rotate(&app, "t0", "t1");

    let sign_in = only(&app);
    assert!(matches!(sign_in.kind, NoticeKind::SignInNotSaved { .. }));
    assert_eq!(sign_in.id, changes.id);
}

/// A write that failed may have left anything, the sign-in in it included.
#[test]
fn a_change_whose_write_failed_before_may_be_a_sign_in() {
    let store = HeldStore::new();
    let app = launched("unsaved-link-failed", &store, mailbox("t0"));
    let link = |target: Option<&str>| {
        app.set_account_link(
            MAILBOX_ID.to_owned(),
            crate::LinkSlot::Calendar,
            target.map(str::to_owned),
        )
    };
    store.refuse_next(1);
    link(Some(CLOUD_ID)).expect_err("refused");
    store.decline_next(1);
    link(None).expect_err("declined");
    assert!(matches!(only(&app).kind, NoticeKind::SignInNotSaved { .. }));
}

/// The store still has what the change was undone to, so there is nothing to ask about. Also
/// before this process has stored anything: the launch read what the store has.
#[test]
fn a_declined_change_that_is_undone_asks_once_and_leaves_nothing_unsaved() {
    let calendar_off: fn(&MailcalApp) = |app| {
        app.set_account_capability(
            MAILBOX_ID.to_owned(),
            crate::AccountCapability::Calendar,
            false,
        )
        .expect_err("declined");
    };
    let shared_mailbox_on: fn(&MailcalApp) = |app| {
        let support = crate::SharedStoreEntry {
            handle: "f".to_owned(),
            name: "support@example.org".to_owned(),
            address: Some("support@example.org".to_owned()),
            holds: crate::SharedUses::of(crate::SharedUse::Mail),
            selected: false,
            listed: true,
        };
        app.set_shared_store(MAILBOX_ID.to_owned(), support, true)
            .expect_err("declined");
    };
    for change in [calendar_off, shared_mailbox_on] {
        let store = HeldStore::new();
        let app = launched("unsaved-undone", &store, mailbox_with_calendar("t0"));
        let kept = store.stored(MAILBOX_ID);
        let asked = store.writes();
        store.decline_next(1);

        change(&app);

        assert_eq!(store.writes(), asked + 1);
        assert_eq!(store.stored(MAILBOX_ID), kept);
        assert!(unsaved(&app).is_empty());
        assert!(app.store_unsaved_sign_ins());
    }
}

/// A notice is pulled after its signal, so each change of it is one.
#[test]
fn the_notices_are_signalled_as_it_comes_and_goes() {
    use std::sync::mpsc;

    use crate::{
        LogLevel, Surface,
        tests::{ChannelObserver, NullLogger, temp_data_dir},
    };

    let store = HeldStore::new();
    let (tx, rx) = mpsc::channel();
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        vec![mailbox("t0")],
        temp_data_dir("unsaved-signal")
            .to_string_lossy()
            .into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(store.handle()),
    )
    .expect("the app boots");
    app.credential_store.clock.stop();
    let signalled = || {
        rx.try_iter()
            .any(|surface| matches!(surface, Surface::Notices))
    };
    // The launch signals them for reasons of its own, all before this.
    while rx.recv_timeout(Duration::from_secs(1)).is_ok() {}

    store.decline_next(1);
    rotate(&app, "t0", "t1");
    assert!(wait_until(SOON, signalled));

    while rx.recv_timeout(Duration::from_secs(1)).is_ok() {}
    app.credential_store.store_refused(Offer::OnceMore);
    assert!(wait_until(SOON, signalled));
    assert!(unsaved(&app).is_empty());
}
