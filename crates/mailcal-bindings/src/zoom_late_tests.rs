//! What the host's store holds of a Zoom account when an answer to an earlier sign-in arrives late,
//! or while another write is under way.

use std::sync::Arc;

use engine_api::AccountId;
use mailcal_account::{Secret, TokenSink, ZoomConfig};

use super::ZoomSink;
use crate::{
    MailcalApp, NoticeKind,
    credential_store::held_store::{HeldStore, app},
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

/// The sink of a sign-in whose token is `token`, the account's until another is connected.
fn sink(app: &MailcalApp, token: &str) -> ZoomSink {
    let sink = app.zoom_sink(grant(token));
    app.account_work.zoom.set_current(ID, sink.sign_in);
    sink
}

fn rotate(app: &MailcalApp, sink: &ZoomSink, held: &str, new: &str) {
    let id = AccountId::try_from(ID).unwrap();
    app.runtime
        .block_on(|| async { sink.refresh_token_rotated(&id, held, new).await });
}

fn refuse(app: &MailcalApp, sink: &ZoomSink, held: &str) {
    let id = AccountId::try_from(ID).unwrap();
    app.runtime
        .block_on(|| async { sink.sign_in_refused(&id, held).await });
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
    let app = app("zoom-late-refusal", &store, Vec::new());
    let sink = sink(&app, "z0");
    store.race(
        ID,
        || refuse(&app, &sink, "z0"),
        vec![Box::new(|| rotate(&app, &sink, "z0", "z1"))],
        false,
    );
    assert_eq!(stored(&store).refresh_token.expose(), "z1");
}

#[test]
fn an_answer_to_the_sign_in_before_changes_nothing() {
    let store = HeldStore::new();
    let app = app("zoom-late-old", &store, Vec::new());
    let before = sink(&app, "z0");
    sign_in(&app, "new");

    rotate(&app, &before, "z0", "z1");
    refuse(&app, &before, "z1");

    let stored = stored(&store);
    assert_eq!(stored.refresh_token.expose(), "new");
    assert!(!stored.sign_in_ended);
    assert!(!says_it_ended(&app));
}

#[test]
fn a_new_sign_in_stored_while_the_one_before_rotates_stays_stored() {
    let store = HeldStore::new();
    let app = app("zoom-late-new", &store, Vec::new());
    let before = sink(&app, "z0");
    store.race(
        ID,
        || sign_in(&app, "new"),
        vec![Box::new(|| rotate(&app, &before, "z0", "z1"))],
        false,
    );
    rotate(&app, &before, "z1", "z2");
    assert_eq!(stored(&store).refresh_token.expose(), "new");
}

#[test]
fn a_rotation_stored_as_the_account_is_disconnected_does_not_bring_it_back() {
    let store = HeldStore::new();
    let app = app("zoom-late-gone", &store, Vec::new());
    app.connect_stored_zoom(&grant("z0")).unwrap();
    let sink = sink(&app, "z0");
    store.race(
        ID,
        || rotate(&app, &sink, "z0", "z1"),
        vec![Box::new(|| {
            Arc::clone(&app).disconnect_zoom(ID.to_owned());
            crate::tests::wait_until(std::time::Duration::from_secs(10), || {
                app.app.service_accounts().is_empty()
            });
        })],
        false,
    );
    rotate(&app, &sink, "z1", "z2");
    refuse(&app, &sink, "z2");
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
        ID,
        || sign_in(&app, "new"),
        vec![Box::new(|| Arc::clone(&app).disconnect_zoom(ID.to_owned()))],
        false,
    );
    disconnected(&app);
    assert_eq!(stored(&store).refresh_token.expose(), "new");
    assert_eq!(app.app.service_accounts().len(), 1);
}

/// Whichever of the two is last, the meetings offered are those of the sign-in there is.
#[test]
fn meetings_are_offered_exactly_while_a_sign_in_is_stored() {
    let store = HeldStore::new();
    let app = app("zoom-late-both", &store, Vec::new());
    for round in 0..400 {
        sign_in(&app, "z0");
        std::thread::scope(|scope| {
            scope.spawn(|| Arc::clone(&app).disconnect_zoom(ID.to_owned()));
            scope.spawn(|| sign_in(&app, "new"));
        });
        disconnected(&app);
        assert_eq!(
            store.stored(ID).is_some(),
            !app.app.service_accounts().is_empty(),
            "round {round}",
        );
    }
}
