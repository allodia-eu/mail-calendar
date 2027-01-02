//! Tests for what survives the browser hop, and what the completed sign-in stores.
//!
//! Discovery is not mocked: a fake authorization server answers whatever it is
//! asked and would prove only that the code calls itself. What is worth pinning is the
//! handle, because every field in it is one a server checks later and somewhere else: a
//! dropped `redirect_uri` is rejected on the next refresh, a dropped `issuer` silently stops
//! checking RFC 9207, and a dropped STARTTLS flag connects an account to a port it does not
//! use.

use super::*;

fn pending() -> PendingImapLogin {
    PendingImapLogin {
        email: "alice@example.com".to_owned(),
        imap_host: "imap.example.com".to_owned(),
        smtp_host: Some("smtp.example.com".to_owned()),
        caldav_base_url: Some("https://dav.example.com".to_owned()),
        carddav_base_url: None,
        uses: None,
        imap_starttls: true,
        smtp_starttls: true,
        client_id: "client-abc".to_owned(),
        client_secret: None,
        authorize_endpoint: "https://login.example.com/authorize".to_owned(),
        token_endpoint: "https://login.example.com/token".to_owned(),
        redirect_uri: "eu.allodia.mailcal://imap-oauth".to_owned(),
        scopes: vec![
            "offline_access".to_owned(),
            "urn:ietf:params:oauth:scope:mail".to_owned(),
        ],
        issuer: Some("https://login.example.com".to_owned()),
        authorization_server: Some("https://login.example.com".to_owned()),
        protected_resources: vec![
            "https://dav.example.com".to_owned(),
            "imap.example.com".to_owned(),
        ],
        resources: vec![
            "imap.example.com".to_owned(),
            "https://dav.example.com".to_owned(),
        ],
        state: "state-xyz".to_owned(),
        verifier: "verifier".to_owned(),
    }
}

#[test]
fn the_pending_handle_round_trips_through_the_host() {
    // The host carries this opaque across a browser hop, so it must survive serialization
    // exactly: a dropped verifier or state fails the exchange with a message that points
    // nowhere near the cause.
    let encoded = serde_json::to_string(&pending()).unwrap();
    let decoded: PendingImapLogin = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.state, "state-xyz");
    assert_eq!(decoded.verifier, "verifier");
    assert_eq!(decoded.redirect_uri, "eu.allodia.mailcal://imap-oauth");
    assert!(decoded.imap_starttls && decoded.smtp_starttls);
}

#[test]
fn the_completed_account_stores_the_grant_and_no_secret_anywhere() {
    let (setup, _grant) = pending().into_grant("rt-value".to_owned(), None);
    let toml = mailcal_account::build_config_toml(&setup).expect("serializable");
    let config = mailcal_account::load_str(&toml).expect("round-trips");

    assert!(config.is_oauth());
    assert!(config.imap.as_ref().unwrap().password.is_none());
    // The calendar rides on the same grant: writing a password there would leave a stored
    // secret nothing ever presents.
    assert!(config.caldav.as_ref().unwrap().password.is_none());
    let grant = config.oauth.as_ref().expect("grant");
    assert_eq!(grant.client_id, "client-abc");
    assert_eq!(grant.refresh_token.expose(), "rt-value");
    assert_eq!(grant.redirect_uri, "eu.allodia.mailcal://imap-oauth");
    assert_eq!(grant.issuer.as_deref(), Some("https://login.example.com"));
    assert!(!format!("{config:?}").contains("rt-value"));
}

#[test]
fn the_detected_transports_survive_into_the_stored_account() {
    // A STARTTLS account signed in over the browser must still dial 143/587. The security
    // travels as a flag across the hop and is the kind of thing a refactor drops silently:
    // the account then connects to a port the provider may not even have open.
    let (setup, _grant) = pending().into_grant("rt".to_owned(), None);
    let config = mailcal_account::load_str(&mailcal_account::build_config_toml(&setup).unwrap())
        .expect("round-trips");
    assert_eq!(config.imap.as_ref().unwrap().addr, "imap.example.com:143");
    assert_eq!(
        config.imap.as_ref().unwrap().security,
        mailcal_account::ConnectionSecurity::StartTls
    );
    let smtp = config.smtp.as_ref().expect("smtp");
    assert_eq!(smtp.addr, "smtp.example.com:587");
    assert_eq!(smtp.security, mailcal_account::ConnectionSecurity::StartTls);
}

#[test]
fn the_uses_chosen_on_the_found_card_survive_the_hop() {
    // The person switched mail off and kept the calendar and an address book found apart from
    // it: the account stores no mail server, and both DAV halves present the grant.
    let chosen = vec![
        crate::AccountCapability::Calendar,
        crate::AccountCapability::Contacts,
    ];
    let login = PendingImapLogin {
        carddav_base_url: Some("https://contacts.example.com".to_owned()),
        uses: crate::account_capability::chosen(Some(chosen))
            .unwrap()
            .as_ref()
            .map(crate::account_capability::names),
        ..pending()
    };
    let encoded = serde_json::to_string(&login).unwrap();
    let decoded: PendingImapLogin = serde_json::from_str(&encoded).unwrap();
    let (setup, _grant) = decoded.into_grant("rt".to_owned(), None);
    let config = mailcal_account::load_str(&mailcal_account::build_config_toml(&setup).unwrap())
        .expect("round-trips");

    assert!(config.imap.is_none() && config.smtp.is_none());
    assert!(config.is_oauth());
    let carddav = config.carddav.as_ref().expect("address book");
    assert_eq!(carddav.base_url, "https://contacts.example.com");
    assert!(carddav.password.is_none());
    assert!(config.caldav.as_ref().unwrap().password.is_none());
}

#[test]
fn an_imap_grant_names_no_rfc_8707_resource() {
    // There is no URI form for an IMAP endpoint in the profile, and a server that scopes
    // tokens by resource applies its default without one. Inventing `imap://…` would risk
    // `invalid_target` on the exchange and on every refresh after it.
    let (_setup, grant) = pending().into_grant("rt".to_owned(), None);
    assert!(grant.resource.is_none());
    assert!(grant.provider_config().resource.is_none());
}

#[test]
fn the_authorization_request_targets_the_address_and_carries_pkce() {
    let start = start_login(pending()).expect("an authorization request");
    assert!(
        start
            .authorization_url
            .starts_with("https://login.example.com/authorize?"),
        "{}",
        start.authorization_url
    );
    assert!(start.authorization_url.contains("client_id=client-abc"));
    assert!(
        start
            .authorization_url
            .contains("code_challenge_method=S256")
    );
    // The address is known, so the provider targets it rather than showing a picker.
    assert!(
        start
            .authorization_url
            .contains("login_hint=alice%40example.com")
    );

    // …and the state and verifier it minted are what the completion will be checked against.
    let decoded: PendingImapLogin = serde_json::from_str(&start.pending).unwrap();
    assert!(!decoded.state.is_empty());
    assert!(!decoded.verifier.is_empty());
    assert!(start.authorization_url.contains(&decoded.state));
}

#[test]
fn the_three_offers_survive_the_ffi_boundary_distinctly() {
    // The middle case is the reason the enum has three arms rather than a flag: collapsing
    // "the provider admits only pre-registered applications" into "no OAuth here" leaves the
    // user with a password form and no idea why.
    assert_eq!(
        ImapAuthOffer::from(ImapAuth::SignIn {
            issuer: "https://login.example.com".to_owned(),
            provider_label: Some("Example Mail".to_owned()),
            password_also_works: true,
        }),
        ImapAuthOffer::SignIn {
            issuer: "https://login.example.com".to_owned(),
            provider_label: Some("Example Mail".to_owned()),
            password_also_works: true,
        }
    );
    assert_eq!(
        ImapAuthOffer::from(ImapAuth::RegistrationNeeded {
            password_also_works: true
        }),
        ImapAuthOffer::RegistrationNeeded {
            password_also_works: true
        }
    );
    assert_eq!(
        ImapAuthOffer::from(ImapAuth::Password),
        ImapAuthOffer::Password
    );
}

#[test]
fn the_stored_grant_keeps_what_decides_where_its_tokens_may_go() {
    // A connect applies the profile's host rule from these two fields, without asking the
    // issuer again; losing either at the TOML round trip would widen or empty it silently.
    let (setup, _grant) = pending().into_grant("rt-value".to_owned(), None);
    let toml = mailcal_account::build_config_toml(&setup).expect("serializable");
    let grant = mailcal_account::load_str(&toml)
        .expect("round-trips")
        .oauth
        .expect("an OAuth account");
    assert_eq!(
        grant.authorization_server.as_deref(),
        Some("https://login.example.com")
    );
    assert_eq!(
        grant.protected_resources,
        ["https://dav.example.com", "imap.example.com"]
    );
    assert!(grant.token_may_reach("https://dav.example.com/"));
    assert!(
        !grant.token_may_reach("https://www.example.com/"),
        "the list replaces the domain"
    );
}

#[test]
fn the_authorization_request_names_each_vouched_resource_once() {
    let start = start_login(pending()).expect("a request");
    let url = url::Url::parse(&start.authorization_url).unwrap();
    let named: Vec<String> = url
        .query_pairs()
        .filter(|(key, _)| key == "resource")
        .map(|(_, value)| value.into_owned())
        .collect();
    assert_eq!(named, ["imap.example.com", "https://dav.example.com"]);
}

/// The access token the exchange returned is the one the account connects with: a server that
/// rotates would otherwise replace the refresh token while the account is still being set up.
#[test]
fn a_completed_sign_in_connects_without_renewing_its_token() {
    let (endpoint, renewals) = crate::tests_credential_ordering::rotating_token_endpoint("rt");
    let app = crate::app_accounts_consent::tests::app("imap-oauth-first-token");
    let pending = PendingImapLogin {
        imap_host: "127.0.0.1:1".to_owned(),
        smtp_host: None,
        caldav_base_url: None,
        token_endpoint: endpoint,
        issuer: None,
        ..pending()
    };
    let config = app
        .complete_imap_login(
            serde_json::to_string(&pending).unwrap(),
            "eu.allodia.mailcal://imap-oauth?code=c&state=state-xyz".to_owned(),
        )
        .expect("the exchange succeeds");

    let added = app.add_account(config).err();

    // The dial asks for the token before it opens the connection nobody answers.
    assert!(matches!(added, Some(MailcalError::Connect(_))), "{added:?}");
    assert_eq!(renewals.load(std::sync::atomic::Ordering::SeqCst), 0);
}
