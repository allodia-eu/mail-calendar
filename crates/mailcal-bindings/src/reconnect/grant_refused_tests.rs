//! An account whose stored sign-in the token endpoint will not renew waits to connect; nobody is
//! asked to sign in again before it was refused three times, the last an hour after the first
//! (`docs/provider-oauth.md` rule 12).
//!
//! Driven through the real constructors over a loopback token endpoint whose answer each test
//! chooses, so what is asserted is what a launch does with that answer.

use std::{
    io::Write,
    net::TcpListener,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};

use super::signin_refused_tests::wait_for;
use crate::{
    LogLevel, MailcalApp,
    tests::{
        ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle,
        refused_twice_before, temp_data_dir,
    },
    tests_credential_ordering::{read_request, rotating_account},
};

const REFUSED: (&str, &str) = (
    "400 Bad Request",
    r#"{"error":"invalid_grant","error_description":"revoked"}"#,
);
const REFUSED_FOR_NOW: (&str, &str) = (
    "400 Bad Request",
    r#"{"error":"invalid_grant","error_description":"try later","temporary":true}"#,
);

type Answer = (&'static str, &'static str);

/// A token endpoint giving one answer until told another.
struct TokenEndpoint {
    url: String,
    answer: Arc<Mutex<Answer>>,
    asked: Arc<AtomicUsize>,
}

impl TokenEndpoint {
    fn answering(answer: Answer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let url = format!("http://{}/token", listener.local_addr().expect("bound"));
        let answer = Arc::new(Mutex::new(answer));
        let asked = Arc::new(AtomicUsize::new(0));
        let (says, seen) = (Arc::clone(&answer), Arc::clone(&asked));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let _ = read_request(&mut stream);
                seen.fetch_add(1, Ordering::SeqCst);
                let (status, body) = *says.lock().unwrap();
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len(),
                    )
                    .as_bytes(),
                );
            }
        });
        Self { url, answer, asked }
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

/// Launches over `config` in `dir`: the app, or the headless worker.
fn launch(dir: &Path, config: String, headless: bool) -> Arc<MailcalApp> {
    let (tx, _rx) = mpsc::channel();
    let boot = if headless {
        MailcalApp::new_background_worker
    } else {
        MailcalApp::new_accounts
    };
    boot(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        vec![config],
        dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::new(
            RecordingCredentialStore::default(),
        ))),
    )
    .expect("the app boots over an account that cannot connect")
}

/// Drops `app` and waits until what cores of one process share of its accounts is gone too, so
/// the next launch is one of another process.
fn quit(app: Arc<MailcalApp>) {
    app.app.settle_preferences();
    let shared = Arc::downgrade(app.registry.accounts());
    drop(app);
    wait_for("the app to be gone", || shared.strong_count() == 0);
}

/// The account whose sign-in `endpoint` renews waits to connect, and nobody is asked anything.
fn waits_without_asking(name: &str, answer: Answer, headless: bool) {
    let endpoint = TokenEndpoint::answering(answer);
    let (config, id) = rotating_account(name, endpoint.url.clone());
    let app = launch(&temp_data_dir(name), config, headless);
    let id = id.as_str().to_owned();
    wait_for("the launch's verdict", || {
        let connectivity = app.connectivity();
        connectivity.unreachable_accounts.contains(&id)
            || connectivity.signin_expired_accounts.contains(&id)
    });
    assert_eq!(endpoint.asked(), 1, "the launch asks once");
    let connectivity = app.connectivity();
    assert_eq!(
        connectivity.signin_expired_accounts,
        Vec::<String>::new(),
        "one refusal asked the person to sign in again"
    );
    assert_eq!(connectivity.unreachable_accounts, std::slice::from_ref(&id));
    wait_for("the account to be queued for a retry", || {
        app.disconnected.lock().unwrap().contains(&id)
    });
}

#[test]
fn one_refusal_asks_nobody_to_sign_in_again() {
    waits_without_asking("refused-once", REFUSED, false);
}

#[test]
fn a_refusal_the_server_calls_temporary_asks_nobody_to_sign_in_again() {
    waits_without_asking("refused-for-now", REFUSED_FOR_NOW, false);
}

#[test]
fn a_headless_launch_refused_once_asks_nobody_to_sign_in_again() {
    waits_without_asking("refused-once-headless", REFUSED, true);
}

/// Waits until `app` settled `id` either way, and answers whether it asks to sign in again.
fn asks_after_launch(app: &MailcalApp, id: &str) -> bool {
    let id = id.to_owned();
    wait_for("the launch's verdict", || {
        let connectivity = app.connectivity();
        connectivity.unreachable_accounts.contains(&id)
            || connectivity.signin_expired_accounts.contains(&id)
    });
    app.connectivity().signin_expired_accounts.contains(&id)
}

/// The refusals are counted across launches: the count is what is stored, and so is when the
/// first one was.
#[test]
fn the_third_refusal_in_over_an_hour_asks_whichever_launch_it_falls_in() {
    let endpoint = TokenEndpoint::answering(REFUSED);
    let (config, id) = rotating_account("refused-thrice", endpoint.url.clone());
    let dir = temp_data_dir("refused-thrice");
    for launch_number in 1..=2 {
        let app = launch(&dir, config.clone(), true);
        assert!(
            !asks_after_launch(&app, id.as_str()),
            "launch {launch_number} asked"
        );
        quit(app);
    }
    // Both were a moment ago; the first is put two hours back.
    let stored = mailcal_account::preferences_path(&dir);
    let mut prefs = mailcal_account::load_preferences(&stored);
    let refusals = prefs
        .sign_in_refusals
        .get_mut(id.as_str())
        .expect("stored refusals");
    assert_eq!(refusals.grant.count, 2);
    refusals.grant.first_at -= 2 * 60 * 60;
    mailcal_account::save_preferences(&stored, &prefs).expect("stored");

    let app = launch(&dir, config, false);
    assert!(asks_after_launch(&app, id.as_str()), "the third asks");
    assert_eq!(endpoint.asked(), 3);
}

/// The refusal that is one too many can come while the app is open, from the token source trying
/// again by itself: no dial and no sync is there to say it, so it is said as it is answered.
#[test]
fn the_last_refusal_needed_asks_in_the_session_it_falls_in() {
    let endpoint = TokenEndpoint::answering(REFUSED);
    let (config, id) = rotating_account("refused-meanwhile", endpoint.url.clone());
    let dir = refused_twice_before("refused-meanwhile", id.as_str());
    let stored = mailcal_account::preferences_path(&dir);
    let mut prefs = mailcal_account::load_preferences(&stored);
    let refusals = prefs.sign_in_refusals.get_mut(id.as_str()).unwrap();
    refusals.grant.count = 1;
    mailcal_account::save_preferences(&stored, &prefs).expect("stored");

    let app = launch(&dir, config, false);
    let account = id;
    let id = account.as_str().to_owned();
    assert!(!asks_after_launch(&app, &id), "the second does not ask");
    wait_for("the account to wait for a retry", || {
        app.disconnected.lock().unwrap().contains(&id)
    });

    let sign_in = app.registry.sign_in(&id);
    let sink = crate::token_sink::token_sink(&app.credential_store);
    let refused = app
        .runtime
        .block_on(|| async { sink.sign_in_refused(&account, sign_in).await });
    assert!(refused.ask);
    wait_for("the person to be asked", || {
        app.connectivity().signin_expired_accounts == [id.clone()]
    });
    assert!(app.connectivity().unreachable_accounts.is_empty());
    // Taken out just after the ask; left in, a Refresh presents the refused grant for nothing.
    wait_for("the account to leave the retry queue", || {
        !app.disconnected.lock().unwrap().contains(&id)
    });
}

/// Any successful renewal forgets the refusals before it.
#[test]
fn a_renewal_forgets_the_refusals_before_it() {
    let endpoint = TokenEndpoint::answering(REFUSED);
    let (config, id) = rotating_account("renewed", endpoint.url.clone());
    let dir = temp_data_dir("renewed");
    let refusals_after = |app: Arc<MailcalApp>| {
        quit(app);
        mailcal_account::load_preferences(mailcal_account::preferences_path(&dir))
            .sign_in_refusals
            .get(id.as_str())
            .map(|refusals| refusals.grant.count)
    };
    let app = launch(&dir, config.clone(), true);
    assert_eq!(refusals_after(app), Some(1));

    *endpoint.answer.lock().unwrap() = (
        "200 OK",
        r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT"}"#,
    );
    let app = launch(&dir, config, true);
    assert_eq!(refusals_after(app), None);
}

/// Once it is asked about, the account no longer reads as one that cannot be reached, and a token
/// endpoint that takes the grant after all withdraws the question by itself.
#[test]
fn a_grant_renewed_after_all_withdraws_the_question() {
    let endpoint = TokenEndpoint::answering(REFUSED);
    let (config, id) = rotating_account("renewed-after-all", endpoint.url.clone());
    let dir = refused_twice_before("renewed-after-all", id.as_str());
    let app = launch(&dir, config, false);
    let id = id.as_str().to_owned();
    assert!(asks_after_launch(&app, &id));
    assert!(app.connectivity().unreachable_accounts.is_empty());
    assert!(
        !app.disconnected.lock().unwrap().contains(&id),
        "a Refresh presents the refused grant for nothing"
    );

    let account = engine_api::AccountId::try_from(id.as_str()).unwrap();
    let sign_in = app.registry.sign_in(&id);
    let sink = crate::token_sink::token_sink(&app.credential_store);
    app.runtime
        .block_on(|| async { sink.sign_in_renewed(&account, sign_in, true).await });

    wait_for("the question to go and the account to be dialled", || {
        app.connectivity().signin_expired_accounts.is_empty()
            && app.connectivity().unreachable_accounts.contains(&id)
            && app.disconnected.lock().unwrap().contains(&id)
    });
}

/// A server can turn down a token its own issuer has just minted, which once is no proof either:
/// the account waits, and is dialled again by itself. When it keeps doing so a new consent may
/// grant what the old one lacks, so the person is asked, and the dials go on, since the server
/// may take the next token yet.
#[test]
fn a_server_that_keeps_refusing_tokens_just_minted_is_asked_about_in_the_end() {
    let endpoint = TokenEndpoint::answering((
        "200 OK",
        r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT"}"#,
    ));
    let (config, _) = rotating_account("token-refused", endpoint.url.clone());
    let (server, requests) = super::signin_refused_tests::refusing_server();
    let mut config = mailcal_account::load_jmap_str(&config).expect("a valid config");
    config.base_url = server;
    let id = config.account_id().expect("a valid id");
    let config = config.to_toml().expect("serializable");
    let dir = temp_data_dir("token-refused");
    let id = id.as_str().to_owned();
    let idle = |app: &MailcalApp| {
        app.redialling.lock().unwrap().is_empty() && app.registry.dialled_later().contains(&id)
    };

    let app = launch(&dir, config.clone(), false);
    assert!(!asks_after_launch(&app, &id));
    assert!(requests.load(Ordering::SeqCst) > 0, "the server was asked");
    wait_for("a later dial to be planned", || idle(&app));
    quit(app);

    // One more refusal, both of them put back past the hour.
    let stored = mailcal_account::preferences_path(&dir);
    let mut prefs = mailcal_account::load_preferences(&stored);
    let refusals = prefs.sign_in_refusals.get_mut(&id).unwrap();
    assert_eq!((refusals.tokens.count, refusals.grant.count), (1, 0));
    refusals.tokens.count = 2;
    refusals.tokens.first_at -= 60 * 60;
    refusals.tokens.last_at -= 30 * 60;
    mailcal_account::save_preferences(&stored, &prefs).expect("stored");

    let app = launch(&dir, config, false);
    assert!(asks_after_launch(&app, &id), "the third asks");
    wait_for("a later dial to be planned", || idle(&app));
    assert!(!app.disconnected.lock().unwrap().contains(&id));

    let before = requests.load(Ordering::SeqCst);
    app.dial_refused_again(&id);
    wait_for("the account to be dialled again", || {
        requests.load(Ordering::SeqCst) > before && idle(&app)
    });
    assert_eq!(
        app.connectivity().signin_expired_accounts,
        std::slice::from_ref(&id)
    );
}
