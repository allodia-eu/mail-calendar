//! What the host's store holds of a Zoom account when an answer to an earlier sign-in arrives late,
//! or while another write is under way.

use std::sync::Arc;

use engine_api::AccountId;
use mailcal_account::{Secret, SignInCredential, SignInNumber, TokenSink, ZoomConfig};

use crate::{
    MailcalApp, NoticeKind,
    account_registry::Offer,
    credential_store::held_store::{HeldStore, app, app_in},
};

const ID: &str = "alice@example.com@zoom.us";

fn grant(token: &str) -> ZoomConfig {
    ZoomConfig {
        email: "alice@example.com".to_owned(),
        client_id: "zoom-client".to_owned(),
        redirect_uri: "http://127.0.0.1/zoom".to_owned(),
        refresh_token: Secret::new(token.to_owned()),
        sign_in_ended: false,
    }
}

/// Connects a sign-in whose token is `token`, and has the number it was given.
fn connected(app: &MailcalApp, token: &str) -> SignInNumber {
    app.connect_stored_zoom(grant(token)).unwrap();
    app.zoom_sign_in(ID).expect("connected")
}

fn rotate(app: &MailcalApp, sign_in: SignInNumber, new: &str) {
    let id = AccountId::try_from(ID).unwrap();
    app.runtime.block_on(|| async {
        app.zoom_sink()
            .refresh_token_rotated(&id, sign_in, new)
            .await
    });
}

fn refuse(app: &MailcalApp, sign_in: SignInNumber) {
    let id = AccountId::try_from(ID).unwrap();
    app.runtime
        .block_on(|| async { app.zoom_sink().sign_in_refused(&id, sign_in).await });
}

/// Keeps a sign-in that just completed.
fn sign_in(app: &MailcalApp, token: &str) {
    app.keep_zoom_sign_in(&grant(token), None).expect("kept");
}

fn stored(store: &HeldStore) -> ZoomConfig {
    mailcal_account::load_zoom_str(&store.stored(ID).expect("stored")).unwrap()
}

fn says_it_ended(app: &MailcalApp) -> bool {
    app.notices()
        .notices
        .iter()
        .any(|notice| matches!(notice.kind, NoticeKind::ZoomSignInEnded { .. }))
}

#[test]
fn a_refusal_stored_while_the_token_rotates_keeps_the_rotated_one() {
    let store = HeldStore::new();
    let dir = crate::tests::refused_twice_before("zoom-late-refusal", ID);
    let app = app_in(&dir, &store, Vec::new());
    let sign_in = connected(&app, "z0");
    store.race(
        &app,
        ID,
        || refuse(&app, sign_in),
        vec![Box::new(|| rotate(&app, sign_in, "z1"))],
        false,
    );
    assert_eq!(stored(&store).refresh_token.expose(), "z1");
}

#[test]
fn an_answer_to_the_sign_in_before_changes_nothing() {
    let store = HeldStore::new();
    let app = app("zoom-late-old", &store, Vec::new());
    let before = connected(&app, "z0");
    sign_in(&app, "new");

    rotate(&app, before, "z1");
    refuse(&app, before);

    let stored = stored(&store);
    assert_eq!(stored.refresh_token.expose(), "new");
    assert!(!stored.sign_in_ended);
    assert!(!says_it_ended(&app));
}

#[test]
fn a_new_sign_in_stored_while_the_one_before_rotates_stays_stored() {
    let store = HeldStore::new();
    let app = app("zoom-late-new", &store, Vec::new());
    let before = connected(&app, "z0");
    store.race(
        &app,
        ID,
        || sign_in(&app, "new"),
        vec![Box::new(|| rotate(&app, before, "z1"))],
        false,
    );
    rotate(&app, before, "z2");
    assert_eq!(stored(&store).refresh_token.expose(), "new");
}

#[test]
fn a_rotation_stored_as_the_account_is_disconnected_does_not_bring_it_back() {
    let store = HeldStore::new();
    let app = app("zoom-late-gone", &store, Vec::new());
    let sign_in = connected(&app, "z0");
    store.race(
        &app,
        ID,
        || rotate(&app, sign_in, "z1"),
        vec![Box::new(|| {
            Arc::clone(&app).disconnect_zoom(ID.to_owned());
            crate::tests::wait_until(std::time::Duration::from_secs(10), || {
                app.app.service_accounts().is_empty()
            });
        })],
        false,
    );
    rotate(&app, sign_in, "z2");
    refuse(&app, sign_in);
    assert_eq!(store.stored(ID), None);
    assert!(!says_it_ended(&app));
}

/// Waits until Disconnect has finished, whatever it came to.
fn disconnected(app: &Arc<MailcalApp>) {
    let done = crate::tests::wait_until(std::time::Duration::from_secs(10), || {
        app.account_work.zoom.disconnect(ID) && {
            app.account_work.zoom.disconnected(ID, None);
            true
        }
    });
    assert!(done, "the disconnect never finished");
}

/// Disconnect is for the sign-in the person saw, not for one completed since.
#[test]
fn a_sign_in_that_completes_as_the_one_before_is_disconnected_stays_connected() {
    let store = HeldStore::new();
    let app = app("zoom-late-press", &store, Vec::new());
    sign_in(&app, "z0");
    store.race(
        &app,
        ID,
        || sign_in(&app, "new"),
        vec![Box::new(|| Arc::clone(&app).disconnect_zoom(ID.to_owned()))],
        false,
    );
    disconnected(&app);
    assert_eq!(stored(&store).refresh_token.expose(), "new");
    assert_eq!(app.app.service_accounts().len(), 1);
}

/// Whichever of the two is last, the meetings offered are those of the sign-in there is. Each does
/// its part under the account's lock and its part with the meetings in turn, and these are the
/// orders in which the one comes between the other's two.
#[test]
fn meetings_are_offered_exactly_while_a_sign_in_is_stored() {
    let store = HeldStore::new();
    let app = app("zoom-late-both", &store, Vec::new());
    let id = AccountId::try_from(ID).unwrap();
    let offered = || !app.app.service_accounts().is_empty();
    let begin = |token: &str| {
        let config = grant(token);
        let credential = SignInCredential::new(token.to_owned());
        let ready = app.ready_zoom(config, credential, None).expect("ready");
        app.adopt_zoom(&ready);
        ready
    };
    let erase = || {
        app.erase_zoom(ID, "alice@example.com", app.zoom_sign_in(ID))
            .expect("erased");
    };

    // Disconnected before its meetings were offered.
    let ready = begin("z0");
    erase();
    app.withdraw_zoom(&id);
    app.offer_zoom(ready, false);
    assert!(!offered());

    // Signed in again before the meetings were withdrawn, and offered after that or before it.
    for offered_first in [false, true] {
        sign_in(&app, "z0");
        erase();
        let mut ready = Some(begin("new"));
        if offered_first {
            app.offer_zoom(ready.take().unwrap(), false);
        }
        app.withdraw_zoom(&id);
        if let Some(ready) = ready {
            app.offer_zoom(ready, false);
        }
        assert!(offered(), "offered first: {offered_first}");
    }
}

/// An erase the store refuses leaves the account in use, and its renewed token still to be stored.
#[test]
fn a_disconnected_account_is_offered_again_only_when_its_erase_was_refused() {
    for refuses_the_erase in [false, true] {
        let store = HeldStore::new();
        let app = app("zoom-refused-gone", &store, Vec::new());
        sign_in(&app, "z0");
        let sign_in = app.zoom_sign_in(ID).expect("connected");
        store.refuse_next(1);
        rotate(&app, sign_in, "z1");
        store.refuse_next(usize::from(refuses_the_erase));

        Arc::clone(&app).disconnect_zoom(ID.to_owned());
        disconnected(&app);
        app.credential_store.store_refused(Offer::NotDeclined);

        let token = store.stored(ID).map(|_| stored(&store).refresh_token);
        let token = token.as_ref().map(Secret::expose);
        assert_eq!(token, refuses_the_erase.then_some("z1"));
        assert_eq!(
            app.app.service_accounts().len(),
            usize::from(refuses_the_erase)
        );
    }
}

#[test]
fn a_token_the_store_refused_is_offered_again() {
    let store = HeldStore::new();
    let app = app("zoom-refused", &store, Vec::new());
    let sign_in = connected(&app, "z0");
    store.refuse_next(1);
    rotate(&app, sign_in, "z1");

    app.credential_store.store_refused(Offer::NotDeclined);

    assert_eq!(stored(&store).refresh_token.expose(), "z1");
}

/// It is no mail account, so no row or page carries the notice, which names it by its address.
#[test]
fn a_declined_zoom_sign_in_is_a_notice_of_the_whole_app() {
    let store = HeldStore::new();
    let app = app("zoom-late-declined", &store, Vec::new());
    let sign_in = connected(&app, "z0");
    let unsaved = || {
        let mut notices = app.notices().notices;
        notices.retain(|notice| matches!(notice.kind, NoticeKind::ZoomSignInNotSaved { .. }));
        notices
    };
    store.decline_next(1);
    rotate(&app, sign_in, "z1");
    let [notice] = &unsaved()[..] else {
        panic!("one notice: {:?}", unsaved());
    };
    assert_eq!((&notice.account, &notice.mark), (&None, &None));
    assert_eq!(notice.title.key, "notice_zoom_sign_in_not_saved");
    assert_eq!(notice.title.args["address"], "alice@example.com");

    app.erase_zoom(ID, "alice@example.com", Some(sign_in))
        .expect("disconnected");
    assert!(unsaved().is_empty());
}
