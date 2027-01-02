//! Tests for [`super::GraphTokenSource`]: what each provider family sends to renew a sign-in, and
//! what the host is told of it.

use std::sync::{Mutex, atomic::Ordering};

use async_trait::async_trait;

use super::{
    test_support::{
        HandClock, exchanged, form_value, mock_token_endpoint, ratcheting_token_endpoint,
        source_at, source_for, source_sharing, token_endpoint, unique_account,
    },
    *,
};
use crate::{GoogleConfig, OAuthGrant, ZoomConfig, http_fake::Reply};

/// Has the next call go back to the server.
fn expire(source: &GraphTokenSource) {
    source.seed_access_token("expired".to_owned(), time::OffsetDateTime::UNIX_EPOCH);
}

/// The sibling property: once a rotation has happened, a later refresh must present the
/// **rotated** token, not the one it was built with. Without this the very next refresh is
/// itself a replay.
#[tokio::test]
async fn a_later_refresh_presents_the_rotated_token() {
    let (endpoint, hits) = ratcheting_token_endpoint("initial-refresh");
    let source = source_at(endpoint, None);

    assert_eq!(source.access_token().await.unwrap(), "AT-1");
    expire(&source);
    assert_eq!(
        source.access_token().await.unwrap(),
        "AT-2",
        "the second refresh presented a stale token and was rejected as a replay",
    );
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}

/// The access token a sign-in brought is used for as long as one a renewal brings.
#[tokio::test]
async fn a_completed_sign_in_asks_for_no_token_until_its_own_runs_out() {
    let (endpoint, hits) = ratcheting_token_endpoint("rt");
    let clock = HandClock::new();
    let credential = SignInCredential::issued_on(clock.clone(), &exchanged("rt", "AT-0"))
        .expect("a refresh token");
    let source = source_sharing(credential, unique_account(), endpoint, None);

    for _ in 0..2 {
        assert_eq!(source.access_token().await.unwrap(), "AT-0");
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        clock.pass(30 * 60);
    }
    assert_eq!(source.access_token().await.unwrap(), "AT-1");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[test]
fn a_sign_in_without_a_refresh_token_has_no_credential() {
    let mut tokens = exchanged("rt", "AT-0");
    tokens.refresh_token = None;
    assert!(SignInCredential::issued(&tokens).is_none());
}

/// What a sink was told: each rotated refresh token, each scope set a refresh named, and the
/// sign-in each of these named.
#[derive(Default)]
struct Recorder {
    sign_ins: Mutex<Vec<SignInNumber>>,
    rotated: Mutex<Vec<String>>,
    granted: Mutex<Vec<Vec<String>>>,
}

#[async_trait]
impl TokenSink for Recorder {
    async fn refresh_token_rotated(
        &self,
        _account: &AccountId,
        sign_in: SignInNumber,
        new_refresh_token: &str,
    ) {
        self.sign_ins.lock().unwrap().push(sign_in);
        self.rotated
            .lock()
            .unwrap()
            .push(new_refresh_token.to_owned());
    }

    async fn scopes_granted(
        &self,
        _account: &AccountId,
        sign_in: SignInNumber,
        granted: &mailcal_oauth::GrantedScopes,
    ) {
        self.sign_ins.lock().unwrap().push(sign_in);
        self.granted
            .lock()
            .unwrap()
            .push(granted.as_slice().to_vec());
    }
}

/// Refreshes once against a token endpoint answering `body`, and returns what the sink heard.
async fn refresh_answered_by(body: &str) -> Arc<Recorder> {
    let recorder = Arc::new(Recorder::default());
    let (endpoint, _hits) = mock_token_endpoint(vec![body.to_owned()]);
    let source = source_at(endpoint, Some(Arc::clone(&recorder) as Arc<dyn TokenSink>));
    source.access_token().await.unwrap();
    recorder
}

#[tokio::test]
async fn a_rotated_refresh_token_is_reported_to_the_sink() {
    let recorder = refresh_answered_by(
        r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT","refresh_token":"ROTATED"}"#,
    )
    .await;
    assert_eq!(recorder.rotated.lock().unwrap().as_slice(), ["ROTATED"]);
}

/// Two cores in one process share a sign-in and each has a sink of its own: each sink hears what
/// its core's source was given, named by the sign-in both refresh.
#[tokio::test]
async fn each_sink_is_told_which_sign_in_was_renewed() {
    let (endpoint, _hits) = ratcheting_token_endpoint("initial-refresh");
    let account = unique_account();
    let credential = SignInCredential::stored("initial-refresh".to_owned());
    let number = credential.number();
    let sinks = [(); 2].map(|()| Arc::new(Recorder::default()));
    let [first, second] = sinks.each_ref().map(|sink| {
        let sink = Arc::clone(sink) as Arc<dyn TokenSink>;
        source_sharing(
            credential.clone(),
            account.clone(),
            endpoint.clone(),
            Some(sink),
        )
    });

    for source in [&first, &second, &first] {
        source.access_token().await.unwrap();
        expire(source);
    }

    let told = sinks.map(|sink| {
        let sign_ins = sink.sign_ins.lock().unwrap().clone();
        (sign_ins, sink.rotated.lock().unwrap().clone())
    });
    let owned = |tokens: &[&str]| tokens.iter().map(|&token| token.to_owned()).collect();
    let expected: [(Vec<SignInNumber>, Vec<String>); 2] = [
        (vec![number; 2], owned(&["rotated-1", "rotated-3"])),
        (vec![number], owned(&["rotated-2"])),
    ];
    assert_eq!(told, expected);
}

/// A new sign-in of the same account refreshes with its own token, whatever became of the one
/// before.
#[tokio::test]
async fn a_new_sign_in_does_not_present_the_token_of_the_one_before() {
    let (endpoint, _hits) = ratcheting_token_endpoint("brand-new");
    let account = unique_account();
    let before = source_for(account.clone(), endpoint.clone(), None);
    let credential = SignInCredential::stored("brand-new".to_owned());
    let after = source_sharing(credential, account, endpoint, None);

    after.access_token().await.expect("the new grant mints");
    assert!(after.sign_in() > before.sign_in());
}

/// Consent withdrawn at the provider reaches this app only as a narrower `scope` on the next
/// refresh, so every refresh that names one hands it on, rotation or not.
#[tokio::test]
async fn the_scope_a_refresh_names_is_reported_to_the_sink() {
    let recorder = refresh_answered_by(
        r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT","scope":"Mail.Read offline_access"}"#,
    )
    .await;
    assert!(recorder.rotated.lock().unwrap().is_empty());
    assert_eq!(
        recorder.granted.lock().unwrap().as_slice(),
        [vec!["Mail.Read".to_owned(), "offline_access".to_owned()]]
    );
}

#[tokio::test]
async fn a_refresh_that_names_no_scope_reports_none() {
    let recorder =
        refresh_answered_by(r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT"}"#)
            .await;
    assert!(recorder.granted.lock().unwrap().is_empty());
}

/// A signed-in account of each family: what it is registered with, and its token source.
fn every_family() -> Vec<(OAuthProviderConfig, Arc<GraphTokenSource>)> {
    let microsoft = crate::load_microsoft_str(
        "[microsoft]\nemail = \"a@example.net\"\nclient_id = \"microsoft\"\ntenant = \"common\"\n\
         redirect_uri = \"app://oauth\"\nscopes = [\"Mail.Read\"]\nrefresh_token = \"r\"\n",
    )
    .unwrap();
    let google: GoogleConfig = crate::load_google_str(
        "[google]\nemail = \"a@example.net\"\nclient_id = \"google\"\nclient_secret = \"gs\"\n\
         redirect_uri = \"app:/oauth\"\nscopes = [\"mail\"]\nrefresh_token = \"r\"\n",
    )
    .unwrap();
    let zoom: ZoomConfig = crate::load_zoom_str(
        "[zoom]\nemail = \"a@example.net\"\nclient_id = \"zoom\"\nredirect_uri = \"app://oauth\"\n\
         refresh_token = \"r\"\n",
    )
    .unwrap();
    let mail: OAuthGrant = toml::from_str(
        "client_id = \"mail\"\nclient_secret = \"ms\"\nrefresh_token = \"r\"\nredirect_uri = \"app://oauth\"\n\
         authorize_endpoint = \"https://mail.example.net/a\"\nscopes = [\"mail\"]\n\
         token_endpoint = \"https://mail.example.net/t\"\nresource = \"https://mail.example.net/r\"\n",
    )
    .unwrap();
    let id = unique_account;
    vec![
        (
            microsoft.provider_config(),
            GraphTokenSource::new(&microsoft, id(), None, None).unwrap(),
        ),
        (
            google.provider_config(),
            crate::google_token_source(&google, id(), None, None).unwrap(),
        ),
        (
            zoom.provider_config(),
            crate::zoom_token_source(&zoom, None, None).unwrap(),
        ),
        (
            mail.provider_config(),
            crate::oauth_token_source(&mail, id(), "a@example.net", None, None, "jmap").unwrap(),
        ),
    ]
}

/// What each family sends to renew a sign-in, and that the token it is given reaches the host.
#[tokio::test]
async fn every_family_renews_with_its_own_registration_and_stores_what_it_is_given() {
    for (mut registration, source) in every_family() {
        let sent = Arc::new(Mutex::new(String::new()));
        let body = Arc::clone(&sent);
        let (endpoint, _) = token_endpoint(move |request| {
            body.lock().unwrap().clone_from(&request.body);
            Reply::Json(
                r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT","refresh_token":"new"}"#
                    .to_owned(),
            )
        });
        registration.token_endpoint = endpoint;
        let host = Arc::new(Recorder::default());
        let source = GraphTokenSource::from_parts(
            &registration,
            source.account.clone(),
            "a@example.net",
            source.sign_in_credential(),
            Some(Arc::clone(&host) as Arc<dyn TokenSink>),
            source.provider,
        )
        .unwrap();
        assert_eq!(source.access_token().await.unwrap(), "AT");

        let sent = sent.lock().unwrap().clone();
        let field = |name: &str| form_value(&sent, name);
        let encoded = |value: &String| value.replace(':', "%3A").replace('/', "%2F");
        assert_eq!(field("grant_type").as_deref(), Some("refresh_token"));
        assert_eq!(field("refresh_token").as_deref(), Some("r"));
        assert_eq!(field("client_id"), Some(registration.client_id.clone()));
        assert_eq!(field("client_secret"), registration.client_secret);
        assert_eq!(
            field("resource"),
            registration.resource.as_ref().map(encoded)
        );
        assert_eq!(field("scope"), None, "{}", registration.client_id);
        assert_eq!(*host.rotated.lock().unwrap(), ["new"]);
    }
}
