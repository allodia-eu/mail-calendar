//! A refresh-token rotation that happens while an account is being connected is not lost, on each
//! of the three paths that open an account: the cold **background worker**, the **foreground app**
//! and **adding an account**. The first two store it at once; an account being added has nothing
//! stored yet, so the token it was last given is stored with it once it has connected.
//!
//! They share one dial and one registry and are tested apart all the same: a path that stops
//! sharing them loses a grant for good.
//!
//! Each drives the real FFI constructor over a **live loopback token endpoint that rotates**. The
//! access token is minted *before* the server is dialled, so the refresh (and its rotation)
//! happens inside the call whether or not the server is reachable. Firing the sink *after* the
//! constructor returns would pass either way, the account being registered by then.

use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

use crate::{
    LogLevel, MailcalApp,
    tests::{
        ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle, temp_data_dir,
    },
};

/// An OAuth JMAP account renewed at `endpoint`, whose **mail host refuses**.
///
/// `who` names the account.
pub(crate) fn rotating_account(who: &str, endpoint: String) -> (String, engine_api::AccountId) {
    let config = mailcal_account::JmapAccountConfig {
        email: format!("{who}@example.com"),
        // Nothing listens here, so the mail connect fails right after the refresh succeeds.
        base_url: "http://127.0.0.1:1".to_owned(),
        password: None,
        token: None,
        oauth: Some(mailcal_account::OAuthGrant {
            client_id: "client-abc".to_owned(),
            client_secret: None,
            refresh_token: mailcal_account::Secret::new("original-refresh".to_owned()),
            authorize_endpoint: "http://127.0.0.1:1/authorize".to_owned(),
            token_endpoint: endpoint,
            redirect_uri: "eu.allodia.mailcal://jmap-oauth".to_owned(),
            scopes: vec!["offline_access".to_owned()],
            resource: None,
            issuer: None,
            authorization_server: None,
            protected_resources: Vec::new(),
            signed_in_as: None,
        }),
        shape: mailcal_account::AccountShape::default(),
    };
    let id = config.account_id().expect("a valid account id");
    (config.to_toml().expect("serializable config"), id)
}

/// Asserts the recorder holds `expected_id`'s config carrying the **rotated** refresh token.
fn assert_rotation_reached_the_store(
    recorder: &RecordingCredentialStore,
    expected_id: &engine_api::AccountId,
    context: &str,
) {
    let written = recorder.persisted.lock().expect("recorder mutex poisoned");
    let (persisted_id, toml) = written.first().unwrap_or_else(|| {
        panic!(
            "{context}: the rotation never reached the store. That is the shape of the bug: the \
             account was connected before it was registered, so the token sink had no entry to \
             update; the next launch then presents the superseded token and a ratcheting server \
             revokes the grant",
        )
    });
    assert_eq!(persisted_id, expected_id.as_str());
    let parsed = mailcal_account::load_jmap_str(toml).expect("valid config TOML");
    assert_eq!(
        parsed.oauth.expect("an oauth grant").refresh_token.expose(),
        "rotated-1",
        "{context}: the persisted config carries the token the rotation replaced",
    );
}

/// **The cold background worker.** It connects every account synchronously and is dropped at the
/// end of its pass, so there is no later moment in which to save a rotation. This is the path that
/// killed a real Fastmail account twice, ~2 days apart.
#[test]
fn a_rotation_during_a_cold_background_worker_connect_reaches_the_store() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config_toml, account_id) = rotating_account("cold-worker", endpoint);
    let data_dir = temp_data_dir("worker-rotation");
    let recorder = Arc::new(RecordingCredentialStore::default());
    let (tx, _rx) = mpsc::channel();

    let app = MailcalApp::new_background_worker(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        vec![config_toml],
        data_dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::clone(&recorder))),
    )
    .expect("a headless worker boots even though the account is unreachable");

    assert_eq!(
        refreshes.load(Ordering::SeqCst),
        1,
        "the connect never refreshed, so this test is not exercising a rotation at all",
    );
    assert_rotation_reached_the_store(&recorder, &account_id, "cold background worker");

    drop(app);
}

/// **The foreground app.** It returns from the constructor with placeholders and dials in the
/// background, so the rotation lands *after* the host is already painting, which is why this waits
/// for it rather than asserting immediately.
///
/// This path was correct before the fix and is included anyway: it now shares its dial and its
/// registration with the worker, and the whole lesson here is that "these two paths are the
/// same" is a claim worth a test rather than a comment.
#[test]
fn a_rotation_during_the_foreground_background_dial_reaches_the_store() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config_toml, account_id) = rotating_account("foreground", endpoint);
    let data_dir = temp_data_dir("foreground-rotation");
    let recorder = Arc::new(RecordingCredentialStore::default());
    let (tx, _rx) = mpsc::channel();

    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        vec![config_toml],
        data_dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::clone(&recorder))),
    )
    .expect("the app boots with a provider-less placeholder");

    // The dial is spawned in the constructor's last statement, so poll rather than sleep a fixed
    // amount: on a loopback endpoint with a refused mail host this lands in milliseconds.
    let arrived = crate::tests::wait_until(std::time::Duration::from_secs(15), || {
        !recorder
            .persisted
            .lock()
            .expect("recorder mutex poisoned")
            .is_empty()
    });
    assert!(
        arrived,
        "the background dial never persisted a rotation ({} refresh(es) reached the endpoint)",
        refreshes.load(Ordering::SeqCst),
    );
    assert_rotation_reached_the_store(&recorder, &account_id, "foreground background dial");

    drop(app);
}

/// **Adding an account.** The interactive path: the account is new, so nothing holds its token but
/// the add itself, and what is stored once it has connected is the token it was last given.
#[test]
fn a_rotation_during_add_account_is_what_is_stored_once_it_connects() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config_toml, account_id) = rotating_calendar(&calendar_server(), endpoint);
    let (app, recorder) = no_accounts_yet("add-account-stored");

    app.add_account(config_toml)
        .expect("the calendar server answers");

    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    let written = recorder.persisted.lock().expect("recorder mutex poisoned");
    let (stored_id, toml) = written.last().expect("the account was stored");
    assert_eq!(stored_id, account_id.as_str());
    let stored = mailcal_account::load_str(toml).expect("valid config TOML");
    assert_eq!(
        stored.oauth.expect("a grant").refresh_token.expose(),
        "rotated-1"
    );
}

/// An add that fails leaves nothing behind: a stored credential would come back as an account
/// nobody added at the next launch.
#[test]
fn a_rotation_during_add_account_is_not_stored_when_the_dial_fails() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config_toml, account_id) = rotating_account("added", endpoint);
    let (app, recorder) = no_accounts_yet("add-account-rotation");

    let added = app.add_account(config_toml);

    assert!(added.is_err(), "nothing is listening on the mail host");
    assert_eq!(
        refreshes.load(Ordering::SeqCst),
        1,
        "the add never refreshed, so this test is not exercising a rotation at all",
    );
    assert!(recorder.persisted.lock().unwrap().is_empty());
    assert!(!app.registry.contains(account_id.as_str()));
}

/// The app with no account set up, and what its host is asked to store.
fn no_accounts_yet(name: &str) -> (Arc<MailcalApp>, Arc<RecordingCredentialStore>) {
    let recorder = Arc::new(RecordingCredentialStore::default());
    let (tx, _rx) = mpsc::channel();
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        Vec::new(),
        temp_data_dir(name).to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::clone(&recorder))),
    )
    .expect("an account-less app boots");
    (app, recorder)
}

/// A calendar server with one calendar, answering every `PROPFIND` alike once it asked who asks.
fn calendar_server() -> String {
    let calendar = (
        "PROPFIND ",
        207,
        r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<d:response><d:href>/dav/home/work/</d:href><d:propstat><d:prop>
<d:current-user-principal><d:href>/dav/alice/</d:href></d:current-user-principal>
<c:calendar-home-set><d:href>/dav/home/</d:href></c:calendar-home-set>
<d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>Work</d:displayname>
</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#,
    );
    // Credentials go only to a server that asks for them.
    let asks = ("PROPFIND ", 401, "");
    let mock = crate::nextcloud_mock::mock_nextcloud(vec![asks, calendar]);
    format!("{}/dav/", mock.base)
}

/// A calendar account at `server` that signs in with a grant renewed at `endpoint`.
fn rotating_calendar(server: &str, endpoint: String) -> (String, engine_api::AccountId) {
    let (config, _) = imap::rotating_imap_account("calendar", endpoint);
    let mut config = mailcal_account::load_str(&config).expect("valid config TOML");
    config.imap = None;
    config.caldav = Some(mailcal_account::CalDavAccount {
        base_url: server.to_owned(),
        username: "alice".to_owned(),
        password: None,
    });
    let id = config.account_id().expect("a valid account id");
    (config.to_toml().expect("serializable config"), id)
}

/// A token endpoint that answers one refresh and **rotates** the refresh token, like Fastmail.
///
/// Deliberately a real socket rather than an injected fake: the property under test is what the
/// boot path does with a rotation the *provider stack* produced, and a hand-driven sink call skips
/// every step where the ordering could go wrong. Returns the URL and the count of refreshes seen,
/// so a test can tell "the rotation was dropped" from "no refresh ever happened", which look
/// identical at the store. It also exchanges a sign-in's code, for `initial`, which counts as no
/// refresh.
pub(crate) fn rotating_token_endpoint(initial: &str) -> (String, Arc<AtomicUsize>) {
    token_endpoint(initial, false)
}

/// [`rotating_token_endpoint`] that takes each token once, as a server does that treats a second
/// use as theft.
fn single_use_token_endpoint(initial: &str) -> (String, Arc<AtomicUsize>) {
    token_endpoint(initial, true)
}

fn token_endpoint(initial: &str, single_use: bool) -> (String, Arc<AtomicUsize>) {
    let refreshes = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&refreshes);
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let addr = listener.local_addr().expect("the bound address");
    let mut live = initial.to_owned();
    std::thread::spawn(move || {
        let mut generation = 0usize;
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let request = read_request(&mut stream);
            // Only count a request that actually presents the live refresh token, so a malformed
            // one cannot make the assertion above pass for the wrong reason.
            let body = if request.contains("grant_type=authorization_code") {
                format!(
                    r#"{{"token_type":"Bearer","expires_in":3600,"access_token":"AT-0","refresh_token":"{live}"}}"#
                )
            } else if request.contains(&format!("refresh_token={live}")) {
                seen.fetch_add(1, Ordering::SeqCst);
                generation += 1;
                if single_use {
                    live = format!("rotated-{generation}");
                }
                format!(
                    r#"{{"token_type":"Bearer","expires_in":3600,"access_token":"AT-{generation}","refresh_token":"rotated-{generation}"}}"#
                )
            } else {
                r#"{"error":"invalid_grant"}"#.to_owned()
            };
            let status = if body.contains("\"error\"") {
                "400 Bad Request"
            } else {
                "200 OK"
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len(),
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (format!("http://{addr}/token"), refreshes)
}

/// Has a person complete a sign-in in `app` at the provider whose token endpoint is `endpoint`.
pub(crate) fn complete_a_sign_in(app: &MailcalApp, endpoint: String) {
    let mut provider = mailcal_oauth::OAuthProviderConfig::zoom("client", "mailcal.test://oauth");
    provider.token_endpoint = endpoint;
    let client = mailcal_oauth::OAuthClient::new(provider).expect("a client");
    let redirect = "mailcal.test://oauth?code=c&state=s";
    app.runtime
        .block_on(|| {
            app.registry
                .exchange_code("test", &client, redirect, ("s", "v"))
        })
        .expect("the exchange succeeds");
}

/// Reads a whole small HTTP request, honouring `Content-Length`: a single `read` can stop on the
/// headers and leave the form body behind, which would make the mock above answer `invalid_grant`
/// to a perfectly good refresh and turn this into a flaky test.
pub(crate) fn read_request(stream: &mut TcpStream) -> String {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    while let Ok(read) = stream.read(&mut buf) {
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..read]);
        let text = String::from_utf8_lossy(&raw).into_owned();
        let Some((headers, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let expected = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())?
            })
            .unwrap_or(0);
        if body.len() >= expected {
            break;
        }
    }
    String::from_utf8_lossy_owned(raw)
}

/// **Two cores over one account refresh once.** The device finding, reduced to a test.
///
/// A host can construct the core twice in one process; on Android a one-time `MailSyncWorker` and
/// the periodic one overlapped, and `MailcalApplication.liveCore` is a `WeakReference`, so a worker
/// can miss a warm core and build a cold one beside it. Measured on a real device, two cold cores 6
/// ms apart produced this:
///
/// ```text
/// 10:58:26.473  oauth: jmap [acct:05f4]: refreshed in 307ms; ... the server ROTATED the refresh token
/// 10:58:26.641  oauth: jmap [acct:05f4]: refreshed in 302ms; ... the server ROTATED the refresh token
/// ```
///
/// Two rotations of one grant from two independent refreshers, each having read the same stored
/// token: so the second presented one the first had already superseded. On a ratcheting server
/// that revokes the grant, and the account is dead at the next launch having worked perfectly all
/// session.
///
/// The endpoint here **counts** refreshes, so the assertion is on the thing the server sees rather
/// than on our own bookkeeping. One is correct; two is a replay.
#[test]
fn two_cores_over_one_account_refresh_once() {
    let (endpoint, refreshes) = rotating_token_endpoint("original-refresh");
    let (config_toml, account_id) = rotating_account("two-cores", endpoint);
    let recorder = Arc::new(RecordingCredentialStore::default());

    // Two cores, built concurrently, exactly as two overlapping workers do it.
    let data_dir = temp_data_dir("two-cores");
    // The mail store is there already, as it is on a device where a worker can overlap another.
    std::fs::create_dir_all(&data_dir).unwrap();
    drop(engine_api::Engine::open(data_dir.join(crate::store_files::STORE_FILE)).unwrap());
    let cores: Vec<_> = (0..2)
        .map(|_| {
            let config_toml = config_toml.clone();
            let recorder = Arc::clone(&recorder);
            let data_dir = data_dir.clone();
            std::thread::spawn(move || {
                let (tx, _rx) = mpsc::channel();
                MailcalApp::new_background_worker(
                    Box::new(ChannelObserver { tx }),
                    Box::new(NullLogger),
                    LogLevel::Info,
                    vec![config_toml],
                    data_dir.to_string_lossy().into_owned(),
                    "Etc/UTC".to_owned(),
                    crate::analytics::test_device(),
                    Box::new(RecordingStoreHandle(recorder)),
                )
                .expect("a headless worker boots even though the account is unreachable")
            })
        })
        .collect();
    let built: Vec<_> = cores
        .into_iter()
        .map(|handle| handle.join().expect("a worker thread panicked"))
        .collect();

    assert_eq!(
        refreshes.load(Ordering::SeqCst),
        1,
        "both cores refreshed the same credential: the second presented a refresh token the first \
         had already superseded, which is the replay a ratcheting server revokes the grant over",
    );
    assert_rotation_reached_the_store(&recorder, &account_id, "two concurrent cores");

    drop(built);
}

// The same property for an IMAP account signed in through its provider.
#[path = "tests_credential_ordering_imap.rs"]
pub(crate) mod imap;

// Two cores of one process over one store.
#[path = "tests_credential_given_up.rs"]
mod given_up;
#[path = "tests_credential_two_cores.rs"]
mod two_cores;
