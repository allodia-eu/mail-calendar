//! What a separate server's own sign-in refuses before anything is asked of a provider. A sign-in
//! that completes is the live suite's (`tests/live/live_calendar_sign_in.rs`).

use std::sync::{Arc, mpsc};

use crate::{
    AccountCapability, LogLevel, MailcalApp, MailcalError,
    tests::{
        ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle, temp_data_dir,
    },
};

const MAILBOX: &str = r#"
[imap]
addr = "127.0.0.1:1"
server_name = "127.0.0.1"
username = "alice@example.com"
password = "typed"

[caldav]
base_url = "https://127.0.0.1:1/dav"
username = "alice@example.com"
password = "typed"
"#;

fn booted(name: &str) -> (Arc<MailcalApp>, String) {
    booted_over(name, MAILBOX)
}

fn booted_over(name: &str, mailbox: &str) -> (Arc<MailcalApp>, String) {
    let config = mailcal_account::load_str(mailbox).unwrap();
    let (tx, _rx) = mpsc::channel();
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        vec![config.to_toml().unwrap()],
        temp_data_dir(name).to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::new(
            RecordingCredentialStore::default(),
        ))),
    )
    .expect("the app boots with placeholders for accounts it cannot reach");
    let id = config.account_id().unwrap().as_str().to_owned();
    (app, id)
}

#[test]
fn a_server_that_does_not_answer_offers_no_sign_in() {
    let (app, id) = booted("dav-oauth-silent");
    let both = vec![AccountCapability::Calendar, AccountCapability::Contacts];

    assert!(!app.separate_server_offers_sign_in(id.clone(), both.clone()));
    let begun = app.begin_separate_server_sign_in(id, both, "mailcal.test://sign-in".to_owned());
    assert!(
        matches!(begun, Err(MailcalError::Connect(_))),
        "{:?}",
        begun.err()
    );
}

#[test]
fn only_a_mailbox_s_calendar_or_contacts_can_be_signed_in_to() {
    let (app, id) = booted("dav-oauth-nothing");

    assert!(!app.separate_server_offers_sign_in(id.clone(), vec![AccountCapability::Mail]));
    assert!(!app.separate_server_offers_sign_in(
        "nobody@example.com".to_owned(),
        vec![AccountCapability::Calendar]
    ));
    let begun = app.begin_separate_server_sign_in(
        id,
        vec![AccountCapability::Mail],
        "mailcal.test://sign-in".to_owned(),
    );
    assert!(
        matches!(begun, Err(MailcalError::Config(_))),
        "{:?}",
        begun.err()
    );
}

/// A sign-in begun for `account_id`, whose redirect is expected to echo the state `s`.
fn pending_for(account_id: &str) -> String {
    pending_at(account_id, "https://127.0.0.1:1/token")
}

fn pending_at(account_id: &str, token_endpoint: &str) -> String {
    serde_json::json!({
        "account_id": account_id,
        "calendar": true,
        "contacts": false,
        "login": "alice@example.com",
        "client_id": "c",
        "client_secret": null,
        "authorize_endpoint": "https://127.0.0.1:1/authorize",
        "token_endpoint": token_endpoint,
        "redirect_uri": "mailcal.test://sign-in",
        "scopes": ["offline_access"],
        "resource": null,
        "issuer": null,
        "authorization_server": "https://127.0.0.1:1",
        "protected_resources": [],
        "state": "s",
        "verifier": "v",
    })
    .to_string()
}

#[test]
fn a_sign_in_started_for_another_account_is_not_completed() {
    let (app, id) = booted("dav-oauth-other");
    let pending = pending_for("someone-else@example.com");

    let completed = app.complete_separate_server_sign_in(
        id,
        pending,
        "mailcal.test://sign-in?code=c&state=s".to_owned(),
    );

    assert!(
        matches!(completed, Err(MailcalError::Config(_))),
        "{:?}",
        completed.err()
    );
    assert_eq!(app.accounts_snapshot().accounts.len(), 1);
}

#[test]
fn a_redirect_from_another_sign_in_is_named_and_its_code_never_exchanged() {
    let (app, id) = booted("dav-oauth-stale");

    // The token endpoint is unreachable, so reaching it would answer `Connect` instead.
    let completed = app.complete_separate_server_sign_in(
        id.clone(),
        pending_for(&id),
        "mailcal.test://sign-in?code=c&state=an-older-request".to_owned(),
    );

    assert!(
        matches!(completed, Err(MailcalError::StaleSignIn)),
        "{:?}",
        completed.err()
    );
    assert_eq!(app.accounts_snapshot().accounts.len(), 1);
}

/// The calendar account connects with the access token the exchange returned.
#[test]
fn a_completed_sign_in_connects_without_renewing_its_token() {
    let (endpoint, renewals) = crate::tests_credential_ordering::rotating_token_endpoint("rt");
    // A calendar server is given the token only once it asks for one.
    let server = crate::dav_rediscovery::tests::answering(
        b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Bearer\r\nContent-Length: 0\r\n\
          Connection: close\r\n\r\n",
    );
    let mailbox = MAILBOX.replace("https://127.0.0.1:1/dav", &server);
    let (app, id) = booted_over("dav-oauth-first-token", &mailbox);

    let completed = app.complete_separate_server_sign_in(
        id.clone(),
        pending_at(&id, &endpoint),
        "mailcal.test://sign-in?code=c&state=s".to_owned(),
    );

    assert!(
        matches!(completed, Err(MailcalError::SignInRefused { .. })),
        "{completed:?}"
    );
    assert_eq!(renewals.load(std::sync::atomic::Ordering::SeqCst), 0);
}

fn issuer(issuer: &str, protected: &[&str], scopes: &[&str]) -> mailcal_oauth::AuthServerMetadata {
    mailcal_oauth::AuthServerMetadata {
        issuer: issuer.to_owned(),
        authorization_endpoint: format!("{issuer}/authorize"),
        token_endpoint: format!("{issuer}/token"),
        registration_endpoint: Some(format!("{issuer}/register")),
        revocation_endpoint: None,
        userinfo_endpoint: None,
        scopes_supported: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        end_session_endpoint: None,
        prompt_values_supported: Vec::new(),
        issuer_parameter_supported: true,
        protected_resources: protected.iter().map(|entry| (*entry).to_owned()).collect(),
    }
}

const BOTH: [mailcal_oauth::DavUse; 2] = [
    mailcal_oauth::DavUse::Calendars,
    mailcal_oauth::DavUse::Contacts,
];

const DAV_SCOPES: [&str; 3] = [
    "offline_access",
    "urn:ietf:params:oauth:scope:calendars",
    "urn:ietf:params:oauth:scope:contacts",
];

#[test]
fn an_issuer_on_the_calendar_servers_site_signs_it_in() {
    let endpoints = ["https://dav.example.com/dav/".to_owned()];

    let scopes = super::usable(
        &issuer("https://auth.example.com", &[], &DAV_SCOPES),
        &endpoints,
        &BOTH,
    );

    assert_eq!(
        scopes.as_deref(),
        Ok(DAV_SCOPES.map(str::to_owned).as_slice())
    );
}

/// The server names the issuer, but only the issuer says where its tokens go: a calendar server
/// on another site naming a provider's sign-in gets no token from it.
#[test]
fn an_issuer_whose_tokens_are_not_for_the_server_is_refused() {
    let endpoints = ["https://dav.example.com/dav/".to_owned()];

    assert!(
        super::usable(
            &issuer("https://accounts.elsewhere.net", &[], &DAV_SCOPES),
            &endpoints,
            &BOTH
        )
        .is_err()
    );
    assert!(
        super::usable(
            &issuer(
                "https://auth.example.com",
                &["https://mail.example.com"],
                &DAV_SCOPES
            ),
            &endpoints,
            &BOTH
        )
        .is_err(),
        "an issuer that lists its resources reaches only those"
    );
    assert!(
        super::usable(
            &issuer(
                "https://accounts.elsewhere.net",
                &["https://dav.example.com/dav"],
                &DAV_SCOPES
            ),
            &endpoints,
            &BOTH
        )
        .is_ok(),
        "an issuer elsewhere that lists the server reaches it"
    );
    assert!(
        super::usable(
            &issuer(
                "https://auth.example.com",
                &["https://dav.example.com:8443", "dav.example.com"],
                &DAV_SCOPES
            ),
            &endpoints,
            &BOTH
        )
        .is_err(),
        "the server's host on another port, or named bare for IMAP, is not the server"
    );
}

#[test]
fn an_issuer_must_register_apps_and_offer_what_moves() {
    let endpoints = ["https://dav.example.com/dav/".to_owned()];
    let mut closed = issuer("https://auth.example.com", &[], &DAV_SCOPES);
    closed.registration_endpoint = None;

    assert!(super::usable(&closed, &endpoints, &BOTH).is_err());
    assert!(
        super::usable(
            &issuer(
                "https://auth.example.com",
                &[],
                &["offline_access", "caldav"]
            ),
            &endpoints,
            &BOTH
        )
        .is_err()
    );
}
