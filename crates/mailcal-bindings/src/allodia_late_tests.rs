//! What the host's store holds of the Allodia account when an answer to an earlier sign-in arrives
//! late, or while another write is under way.

use mailcal_oauth::{Secret, TokenSet};

use crate::{
    AllodiaGrantHealth, MailcalApp,
    account_registry::Offer,
    allodia::{ACCOUNT_ID, StoredAccount},
    credential_store::held_store::{HeldStore, app},
};

fn account(token: &str) -> StoredAccount {
    StoredAccount {
        id: Some("person-1".to_owned()),
        email: "person@example.test".to_owned(),
        name: None,
        refresh_token: token.to_owned(),
        granted_scopes: Some(vec!["openid".to_owned()]),
        end_session_endpoint: None,
    }
}

fn signed_in(app: &MailcalApp, token: &str) {
    *app.allodia.lock().unwrap() = Some(account(token));
}

/// The service's answer to a refresh that presented `presented`.
fn rotate(app: &MailcalApp, presented: &str, new: &str) {
    app.store_rotated_allodia_grant(presented, new);
}

fn narrowed(app: &MailcalApp, presented: &str) {
    app.record_allodia_grant_scopes(
        presented,
        &TokenSet {
            access_token: Secret::new("AT".to_owned()),
            refresh_token: None,
            expires_at: time::OffsetDateTime::now_utc(),
            scope: "openid offline_access".to_owned(),
            token_type: "Bearer".to_owned(),
            username: None,
        },
    );
}

fn refused(app: &MailcalApp, presented: &str) {
    app.note_refused_allodia_grant(presented, AllodiaGrantHealth::SignedOut);
}

/// Keeps a sign-in that just completed.
fn sign_in(app: &MailcalApp, token: &str) {
    app.keep_allodia_sign_in(account(token)).expect("kept");
}

fn stored(store: &HeldStore) -> StoredAccount {
    let mut configs = vec![store.stored(ACCOUNT_ID).expect("stored")];
    crate::allodia::take_stored(&mut configs).expect("an Allodia grant")
}

fn held(app: &MailcalApp) -> StoredAccount {
    app.allodia.lock().unwrap().clone().expect("signed in")
}

#[test]
fn a_sign_out_endpoint_stored_while_the_token_rotates_keeps_the_rotated_one() {
    let store = HeldStore::new();
    let app = app("allodia-late-endpoint", &store, Vec::new());
    signed_in(&app, "a0");
    store.race(
        &app,
        ACCOUNT_ID,
        || app.adopt_discovered_end_session(Some("https://new.example.test/end")),
        vec![Box::new(|| rotate(&app, "a0", "a1"))],
        false,
    );
    let stored = stored(&store);
    assert_eq!(stored.refresh_token, "a1");
    assert_eq!(
        stored.end_session_endpoint.as_deref(),
        Some("https://new.example.test/end")
    );
}

#[test]
fn an_answer_to_the_sign_in_before_changes_nothing() {
    let store = HeldStore::new();
    let app = app("allodia-late-old", &store, Vec::new());
    signed_in(&app, "a0");
    sign_in(&app, "new");

    rotate(&app, "a0", "a1");
    narrowed(&app, "a0");
    refused(&app, "a0");

    assert_eq!(stored(&store).refresh_token, "new");
    assert_eq!(held(&app).refresh_token, "new");
    assert_eq!(held(&app).granted_scopes, Some(vec!["openid".to_owned()]));
    assert_ne!(app.allodia_health(), AllodiaGrantHealth::SignedOut);
}

#[test]
fn a_new_sign_in_stored_while_the_one_before_rotates_stays_stored() {
    let store = HeldStore::new();
    let app = app("allodia-late-new", &store, Vec::new());
    signed_in(&app, "a0");
    store.race(
        &app,
        ACCOUNT_ID,
        || sign_in(&app, "new"),
        vec![Box::new(|| rotate(&app, "a0", "a1"))],
        false,
    );
    rotate(&app, "a1", "a2");
    assert_eq!(stored(&store).refresh_token, "new");
    assert_eq!(held(&app).refresh_token, "new");
}

#[test]
fn a_rotation_stored_as_the_account_signs_out_does_not_bring_it_back() {
    let store = HeldStore::new();
    let app = app("allodia-late-out", &store, Vec::new());
    signed_in(&app, "a0");
    store.race(
        &app,
        ACCOUNT_ID,
        || rotate(&app, "a0", "a1"),
        vec![Box::new(|| {
            app.sign_out_of_allodia().expect("signed out");
        })],
        false,
    );
    rotate(&app, "a1", "a2");
    assert_eq!(store.stored(ACCOUNT_ID), None);
}

/// The access token of a refresh that was under way when the sign-in was replaced belongs to the
/// one before, and the service refuses it for the new one.
#[test]
fn a_token_minted_for_the_sign_in_before_is_not_held_for_the_new_one() {
    let tokens = super::Tokens::default();
    let runtime = crate::runtime::build_runtime().expect("a runtime");
    let minted = runtime
        .block_on(|| {
            tokens.minted("a test", || async {
                tokens.grant_replaced();
                Ok(TokenSet {
                    access_token: Secret::new("old".to_owned()),
                    refresh_token: None,
                    expires_at: time::OffsetDateTime::now_utc() + time::Duration::hours(1),
                    scope: String::new(),
                    token_type: "Bearer".to_owned(),
                    username: None,
                })
            })
        })
        .expect("minted");
    assert_eq!(minted.token, "old");
    assert_ne!(minted.sign_in, tokens.sign_in());
    assert_eq!(tokens.held(), None);
}

/// An access token outlives its sign-in by up to an hour, and the service refuses it from the
/// moment another replaces it.
#[test]
fn a_refused_access_token_of_the_sign_in_before_says_nothing_about_the_new_one() {
    let store = HeldStore::new();
    let app = app("allodia-late-access", &store, Vec::new());
    signed_in(&app, "a0");
    let before = app.allodia_tokens.sign_in();
    sign_in(&app, "new");

    let refused = allodia_license::Error::Unauthorized;
    let drawn = app.classify_allodia_failure(before, &refused);
    let _ = app.report_allodia(before, refused);

    assert!(matches!(drawn, crate::AllodiaPurchaseError::Unreachable));
    assert_ne!(app.allodia_health(), AllodiaGrantHealth::SignedOut);

    let _ = app.report_allodia(
        app.allodia_tokens.sign_in(),
        allodia_license::Error::Unauthorized,
    );
    assert_eq!(app.allodia_health(), AllodiaGrantHealth::SignedOut);
}

#[test]
fn a_token_the_store_refused_is_offered_again() {
    let store = HeldStore::new();
    let app = app("allodia-refused", &store, Vec::new());
    signed_in(&app, "a0");
    store.refuse_next(1);
    rotate(&app, "a0", "a1");

    app.credential_store.store_refused(Offer::NotDeclined);

    assert_eq!(stored(&store).refresh_token, "a1");
}

/// It is no mail account, so no row or page carries the notice, which names it by its address.
#[test]
fn a_declined_allodia_sign_in_is_a_notice_of_the_whole_app() {
    let store = HeldStore::new();
    let app = app("allodia-late-declined", &store, Vec::new());
    signed_in(&app, "a0");
    let unsaved = || {
        let mut notices = app.notices().notices;
        notices.retain(|notice| {
            matches!(notice.kind, crate::NoticeKind::AllodiaSignInNotSaved { .. })
        });
        notices
    };
    store.decline_next(1);
    rotate(&app, "a0", "a1");
    let [notice] = &unsaved()[..] else {
        panic!("one notice: {:?}", unsaved());
    };
    assert_eq!((&notice.account, &notice.mark), (&None, &None));
    assert_eq!(notice.title.key, "notice_allodia_sign_in_not_saved");
    assert_eq!(notice.title.args["address"], "person@example.test");

    // Its own notice asks for a new sign-in instead.
    refused(&app, "a1");
    assert!(unsaved().is_empty());
}
