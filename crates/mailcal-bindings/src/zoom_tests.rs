//! Zoom accounts through `dispatch` and the Videoconferencing page: the grants boot takes out and
//! connects, the sign-in held as the core's one browser sign-in with its Cancel, what one that did
//! not complete says, and Disconnect run off the caller's thread. Nothing here reaches Zoom: a
//! sign-in is put in the browser by the slot itself.

use std::{
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

use engine_api::AccountId;
use mailcal_account::{Secret, SignInNumber, TokenSink, ZoomConfig};

use super::{SIGN_IN, ZoomSink, take_stored, zoom_redirect};
use crate::{
    AccountChangeRefusal, AccountPageIntent, BrowserSignInStage, Intent, LogLevel, MailcalApp,
    MeetingServiceIntent, Notice, NoticeAction, NoticeKind, NoticeScreens, NoticeSeverity,
    SignInBrowserEnd, ZoomAccount, ZoomFailure, ZoomSection,
    account_page::browser::{Began, Pending, Start, Target},
    tests::{
        ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle,
        refused_twice_before, temp_data_dir, wait_until,
    },
};

const REDIRECT: &str = "http://127.0.0.1:4567/zoom";

fn grant(who: &str) -> ZoomConfig {
    ZoomConfig {
        email: format!("{who}@example.com"),
        client_id: "zoom-client".to_owned(),
        redirect_uri: "http://127.0.0.1/zoom".to_owned(),
        refresh_token: Secret::new(format!("{who}-refresh")),
        sign_in_ended: false,
    }
}

fn booted(name: &str, configs: Vec<String>) -> (Arc<MailcalApp>, Arc<RecordingCredentialStore>) {
    booted_in(&temp_data_dir(name), configs)
}

fn booted_in(
    data_dir: &std::path::Path,
    configs: Vec<String>,
) -> (Arc<MailcalApp>, Arc<RecordingCredentialStore>) {
    let recorder = Arc::new(RecordingCredentialStore::default());
    let (tx, _rx) = mpsc::channel();
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        configs,
        data_dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::clone(&recorder))),
    )
    .expect("the app boots");
    (app, recorder)
}

fn send(app: &MailcalApp, intent: MeetingServiceIntent) {
    app.dispatch(Intent::MeetingServices { intent });
}

fn section(app: &MailcalApp) -> ZoomSection {
    app.videoconferencing_page()
        .zoom
        .expect("a Zoom account is connected, or the build connects one")
}

fn until(app: &MailcalApp, done: impl Fn(&ZoomSection) -> bool) -> ZoomSection {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let section = section(app);
        if done(&section) {
            return section;
        }
        assert!(
            Instant::now() < deadline,
            "the section never got there: {section:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Puts a Zoom sign-in in the browser with `pending`, as Zoom's answer would: answers its attempt.
fn in_browser(app: &MailcalApp, pending: &str) -> u64 {
    let browser = &app.account_work.browser;
    let Start::Begin { attempt, .. } = browser.start(SIGN_IN, Target::Zoom, &[], false) else {
        panic!("nothing else is out");
    };
    let began = Began {
        pending: Pending::Zoom(pending.to_owned()),
        url: "https://zoom.test/oauth/authorize".to_owned(),
        redirect_uri: Some(REDIRECT.to_owned()),
        unreached: Vec::new(),
    };
    browser.began(attempt, began).expect("the attempt is out");
    attempt
}

#[test]
fn a_zoom_grant_is_taken_out_of_the_stored_configs_and_is_no_mail_account() {
    let zoom = grant("alice").to_toml().unwrap();
    let mail = "[imap]\naddr = \"127.0.0.1:1\"\n".to_owned();
    let mut configs = vec![mail.clone(), zoom.clone()];
    let taken = take_stored(&mut configs);
    assert_eq!(configs, std::slice::from_ref(&mail));
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].email, "alice@example.com");
    assert!(crate::is_reserved_config(zoom));
    assert!(!crate::is_reserved_config(mail));
}

#[test]
fn each_stored_zoom_account_is_listed_and_disconnected_off_the_callers_thread() {
    let configs = vec![
        grant("alice").to_toml().unwrap(),
        grant("bob").to_toml().unwrap(),
    ];
    let (app, store) = booted("zoom-boot", configs);
    assert!(
        app.accounts_snapshot().accounts.is_empty(),
        "no mail account"
    );
    let idle = |who: &str| ZoomAccount {
        account: format!("{who}@example.com@zoom.us"),
        address: format!("{who}@example.com"),
        disconnect: crate::ControlState {
            enabled: true,
            running: false,
        },
    };
    assert_eq!(section(&app).accounts, [idle("alice"), idle("bob")]);

    let alice = "alice@example.com@zoom.us".to_owned();
    send(
        &app,
        MeetingServiceIntent::Disconnect {
            account: alice.clone(),
        },
    );
    let after = until(&app, |section| section.accounts.len() == 1);
    assert_eq!(after.accounts, [idle("bob")]);
    assert!(after.failure.is_none());
    assert_eq!(*store.deleted.lock().unwrap(), std::slice::from_ref(&alice));

    // An account no longer connected is not disconnected twice.
    send(&app, MeetingServiceIntent::Disconnect { account: alice });
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(store.deleted.lock().unwrap().len(), 1);
}

#[test]
fn an_account_whose_sign_in_the_store_kept_stays_connected_and_says_so() {
    let (app, store) = booted("zoom-kept", vec![grant("alice").to_toml().unwrap()]);
    store.refuse_delete.store(true, Ordering::SeqCst);
    send(
        &app,
        MeetingServiceIntent::Disconnect {
            account: "alice@example.com@zoom.us".to_owned(),
        },
    );
    let after = until(&app, |section| section.failure.is_some());
    assert_eq!(
        after.failure,
        Some(ZoomFailure::Disconnect {
            address: "alice@example.com".to_owned()
        })
    );
    assert_eq!(after.accounts.len(), 1);
    assert!(after.accounts[0].disconnect.enabled && !after.accounts[0].disconnect.running);
}

#[test]
fn a_sign_in_in_the_browser_is_drawn_on_the_section_and_cancel_ends_it_quietly() {
    let (app, _store) = booted("zoom-cancel", vec![grant("alice").to_toml().unwrap()]);
    app.account_work.browser.set_opening(Duration::ZERO);
    let attempt = in_browser(&app, "{}");
    let out = app.browser_sign_in().expect("the driver opens it");
    assert_eq!(out.attempt, attempt);
    assert!(matches!(
        out.stage,
        BrowserSignInStage::InBrowser { redirect_uri: Some(ref uri), .. } if uri == REDIRECT
    ));
    assert_eq!(section(&app).browser, Some(out));

    send(&app, MeetingServiceIntent::CancelSignIn { attempt });
    let after = section(&app);
    assert!(after.browser.is_none() && after.failure.is_none());
    assert!(app.browser_sign_in().is_none());
}

#[test]
fn a_redirect_that_does_not_complete_says_why_and_stores_nothing() {
    let (app, store) = booted("zoom-refused", vec![grant("alice").to_toml().unwrap()]);
    let attempt = in_browser(&app, "not a handle");
    app.dispatch(Intent::AccountPage {
        intent: AccountPageIntent::SignInBrowserEnded {
            account: SIGN_IN.to_owned(),
            attempt,
            end: SignInBrowserEnd::Redirected {
                callback_url: format!("{REDIRECT}?code=c&state=s"),
            },
        },
    });
    let after = until(&app, |section| section.failure.is_some());
    assert!(matches!(
        after.failure,
        Some(ZoomFailure::SignIn {
            refusal: AccountChangeRefusal::Other { .. }
        })
    ));
    assert!(after.browser.is_none());
    assert!(store.persisted.lock().unwrap().is_empty());
    assert_eq!(after.accounts.len(), 1);
}

#[test]
fn a_client_with_nowhere_to_listen_is_told_the_browser_was_not_opened() {
    let (app, _store) = booted("zoom-nowhere", vec![grant("alice").to_toml().unwrap()]);
    send(
        &app,
        MeetingServiceIntent::ConnectZoom {
            redirect_uri: String::new(),
        },
    );
    let after = until(&app, |section| section.failure.is_some());
    assert_eq!(
        after.failure,
        Some(ZoomFailure::SignIn {
            refusal: AccountChangeRefusal::BrowserNotOpened
        })
    );
}

#[test]
fn zoom_returns_to_the_clients_loopback_port_at_its_own_path() {
    assert_eq!(
        zoom_redirect("http://127.0.0.1:4567/").as_deref(),
        Some("http://127.0.0.1:4567/zoom")
    );
    assert_eq!(
        zoom_redirect("http://[::1]:8080/callback?x=1").as_deref(),
        Some("http://[::1]:8080/zoom")
    );
    assert_eq!(zoom_redirect("eu.allodia.mailcal://zoom"), None);
    assert_eq!(zoom_redirect("http://zoom.test:4567/"), None);
}

#[test]
fn connect_zoom_is_offered_only_where_the_build_carries_a_zoom_client() {
    let (app, _store) = booted("zoom-offered", Vec::new());
    let page = app.videoconferencing_page();
    if mailcal_oauth::credentials::zoom_client_id().is_none() {
        assert_eq!(page.zoom, None);
        assert!(super::begin(REDIRECT).is_err());
        return;
    }
    let section = page.zoom.expect("Connect Zoom is offered");
    assert!(section.accounts.is_empty());
    assert_eq!(
        section.connect,
        Some(crate::ControlState {
            enabled: true,
            running: false
        })
    );
    let began = super::begin("http://127.0.0.1:4567/").unwrap();
    assert!(began.url.starts_with("https://zoom.us/oauth/authorize?"));
    assert!(began.url.contains("code_challenge_method=S256"));
    assert_eq!(began.redirect_uri.as_deref(), Some(REDIRECT));
}

/// `who`'s Zoom account, connected, with the sink it reports to and its sign-in.
fn connected(app: &MailcalApp, who: &str) -> (ZoomSink, AccountId, SignInNumber) {
    let config = grant(who);
    let id = config.account_id().unwrap();
    app.connect_stored_zoom(config).unwrap();
    let sign_in = app.zoom_sign_in(id.as_str()).expect("connected");
    (app.zoom_sink(), id, sign_in)
}

/// A rotation reaches the host's store at once: the token it replaces no longer refreshes.
#[test]
fn a_rotated_refresh_token_is_stored_over_the_old_one() {
    let (app, store) = booted("zoom-rotated", Vec::new());
    let (sink, id, sign_in) = connected(&app, "alice");
    app.runtime.block_on(|| async {
        sink.refresh_token_rotated(&id, sign_in, "rotated-1").await;
        sink.refresh_token_rotated(&id, sign_in, "rotated-2").await;
    });

    let persisted = store.persisted.lock().unwrap();
    assert_eq!(persisted.len(), 2);
    assert_eq!(persisted[1].0, "alice@example.com@zoom.us");
    let stored = mailcal_account::load_zoom_str(&persisted[1].1).unwrap();
    assert_eq!(stored.refresh_token.expose(), "rotated-2");
    assert_eq!(stored.email, "alice@example.com");
}

/// One refusal says nothing: the grant stays as it is, and there is no notice.
#[test]
fn a_grant_refused_once_is_not_ended() {
    let (app, store) = booted("zoom-refused-once", Vec::new());
    let (sink, id, sign_in) = connected(&app, "alice");
    let refused = app
        .runtime
        .block_on(|| async { sink.sign_in_refused(&id, sign_in).await });

    assert!(!refused.ask);
    assert!(store.persisted.lock().unwrap().is_empty());
    assert!(zoom_notices(&app).is_empty());
}

/// A grant Zoom refused often enough is stored as ended, and its notice says whose it is; a
/// renewal after all takes both back.
#[test]
fn a_refused_grant_is_stored_as_ended() {
    let dir = refused_twice_before("zoom-refused-grant", "alice@example.com@zoom.us");
    let (app, store) = booted_in(&dir, Vec::new());
    let (sink, id, sign_in) = connected(&app, "alice");
    app.runtime
        .block_on(|| async { sink.sign_in_refused(&id, sign_in).await });

    let stored =
        |at: usize| mailcal_account::load_zoom_str(&store.persisted.lock().unwrap()[at].1).unwrap();
    let ended = stored(0);
    assert!(ended.sign_in_ended);
    assert_eq!(ended.refresh_token.expose(), "alice-refresh");
    let [notice] = zoom_notices(&app).try_into().expect("alice's notice");
    assert_eq!(
        notice.kind,
        NoticeKind::ZoomSignInEnded {
            address: "alice@example.com".to_owned()
        }
    );

    app.runtime
        .block_on(|| async { sink.sign_in_renewed(&id, sign_in, true).await });
    assert!(!stored(1).sign_in_ended);
    assert!(zoom_notices(&app).is_empty());
}

fn ended(who: &str) -> ZoomConfig {
    ZoomConfig {
        sign_in_ended: true,
        ..grant(who)
    }
}

fn zoom_notices(app: &MailcalApp) -> Vec<Notice> {
    app.notices()
        .notices
        .into_iter()
        .filter(|notice| matches!(notice.kind, NoticeKind::ZoomSignInEnded { .. }))
        .collect()
}

#[test]
fn a_grant_zoom_refused_is_a_notice_until_the_account_is_connected_again() {
    let configs = vec![
        ended("alice").to_toml().unwrap(),
        grant("bob").to_toml().unwrap(),
    ];
    let (app, _store) = booted("zoom-ended", configs);
    let [notice] = zoom_notices(&app).try_into().expect("alice's notice alone");
    assert_eq!(
        notice.kind,
        NoticeKind::ZoomSignInEnded {
            address: "alice@example.com".to_owned()
        }
    );
    assert_eq!(notice.action, Some(NoticeAction::ConnectZoom));
    assert_eq!(notice.severity, NoticeSeverity::Degraded);
    assert_eq!(notice.screens, NoticeScreens::Everywhere);
    assert_eq!(
        notice.account, None,
        "no mail account row or page carries it"
    );
    assert!(!notice.dismissible && !notice.running && !notice.remedy_failed);
    assert_eq!(
        section(&app).accounts.len(),
        2,
        "it stays listed, with its Disconnect"
    );

    app.keep_zoom_sign_in(&grant("alice"), None).unwrap();
    assert!(zoom_notices(&app).is_empty());
    assert_eq!(section(&app).accounts.len(), 2);
}

#[test]
fn disconnecting_an_account_zoom_refused_takes_its_notice_away() {
    let configs = vec![
        ended("alice").to_toml().unwrap(),
        grant("bob").to_toml().unwrap(),
    ];
    let (app, _store) = booted("zoom-ended-gone", configs);
    send(
        &app,
        MeetingServiceIntent::Disconnect {
            account: "alice@example.com@zoom.us".to_owned(),
        },
    );
    until(&app, |section| section.accounts.len() == 1);
    assert!(zoom_notices(&app).is_empty());
}

#[test]
fn the_notice_runs_while_zoom_is_connected_again_and_says_when_that_failed() {
    let (app, _store) = booted("zoom-ended-retry", vec![ended("alice").to_toml().unwrap()]);
    let attempt = in_browser(&app, "not a handle");
    assert!(zoom_notices(&app)[0].running);

    app.dispatch(Intent::AccountPage {
        intent: AccountPageIntent::SignInBrowserEnded {
            account: SIGN_IN.to_owned(),
            attempt,
            end: SignInBrowserEnd::Redirected {
                callback_url: format!("{REDIRECT}?code=c&state=s"),
            },
        },
    });
    until(&app, |section| section.failure.is_some());
    // The notice is marked after the section, and signalled on its own.
    assert!(wait_until(Duration::from_secs(10), || {
        zoom_notices(&app).iter().any(|notice| notice.remedy_failed)
    }));
    let [notice] = zoom_notices(&app).try_into().expect("it still stands");
    assert!(!notice.running);
}
