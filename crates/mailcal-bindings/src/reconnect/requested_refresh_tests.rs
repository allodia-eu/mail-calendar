//! A refresh someone asked for is reported in flight until its pass and the re-dial it started
//! have ended, and ends on a pass that finds nothing and on one that fails
//! (`docs/sync-progress.md`).
//!
//! Driven through the real constructor over loopback servers, so what ends the refresh is what
//! the network does.

use std::{
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use super::{
    refresh_redial_tests::silent_server,
    signin_refused_tests::{account, boot, refusing_server, wait_for},
};
use crate::{
    Intent, LogLevel, MailcalApp,
    tests::{ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle},
};

/// Whether each refresh control is running: mail, calendar, contacts.
fn running(app: &MailcalApp) -> (bool, bool, bool) {
    let refresh = app.sync_progress().requested_refresh;
    for control in [refresh.mail, refresh.calendar, refresh.contacts] {
        assert_eq!(
            control.enabled, !control.running,
            "a running control is held"
        );
    }
    (
        refresh.mail.running,
        refresh.calendar.running,
        refresh.contacts.running,
    )
}

/// A server that keeps each connection for `hold` before hanging up on it, and how many it took.
fn slow_server(hold: Duration) -> (String, Arc<AtomicUsize>) {
    let connections = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&connections);
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let addr = listener.local_addr().expect("the bound address");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            seen.fetch_add(1, Ordering::SeqCst);
            std::thread::spawn(move || {
                std::thread::sleep(hold);
                drop(stream);
            });
        }
    });
    (format!("http://{addr}"), connections)
}

/// Waits up to `limit` for `done`, which `wait_for`'s five seconds are too short for a dial.
fn wait_long(what: &str, limit: Duration, done: impl Fn() -> bool) {
    let deadline = Instant::now() + limit;
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_refresh_stays_up_while_the_redial_it_started_runs() {
    let (base_url, connections) = slow_server(Duration::from_millis(2500));
    let (config, id) = account("slow", &base_url);
    let app = boot!(new_accounts, "requested-refresh-redial", config);
    let id = id.as_str().to_owned();
    wait_long("the launch's dial", Duration::from_secs(40), || {
        app.redialling.lock().unwrap().is_empty() && app.disconnected.lock().unwrap().contains(&id)
    });
    assert_eq!(running(&app), (false, false, false), "nothing was asked");

    let before = connections.load(Ordering::SeqCst);
    app.dispatch(Intent::RefreshCalendar);
    assert_eq!(running(&app), (false, true, false), "up from the press");

    // The calendar pass has nothing to fetch and ends at once; the refresh is still up well past
    // the time it stays up for, because its dial has not answered.
    wait_for("the dial to start", || {
        connections.load(Ordering::SeqCst) > before
    });
    std::thread::sleep(Duration::from_millis(1200));
    assert!(
        !app.redialling.lock().unwrap().is_empty(),
        "the dial is still out"
    );
    assert_eq!(
        running(&app),
        (false, true, false),
        "the re-dial holds the refresh"
    );

    wait_long("the refresh to end", Duration::from_secs(40), || {
        running(&app) == (false, false, false)
    });
    assert!(
        app.redialling.lock().unwrap().is_empty(),
        "it ended with its dial"
    );
}

#[test]
fn a_refresh_whose_redial_fails_ends() {
    let (base_url, connections) = silent_server();
    let (config, id) = account("silent", &base_url);
    let app = boot!(new_accounts, "requested-refresh-failed", config);
    let id = id.as_str().to_owned();
    wait_for("the launch's outage", || {
        app.connectivity().unreachable_accounts.contains(&id)
            && app.redialling.lock().unwrap().is_empty()
    });

    let before = connections.load(Ordering::SeqCst);
    app.dispatch(Intent::RefreshContacts);
    assert_eq!(running(&app), (false, false, true));
    wait_for("the dial", || connections.load(Ordering::SeqCst) > before);
    wait_long("the refresh to end", Duration::from_secs(20), || {
        running(&app) == (false, false, false)
    });
    assert!(app.connectivity().unreachable_accounts.contains(&id));
}

/// A sign-in the server refused is not dialled again, so a refresh has nothing to do.
#[test]
fn a_refresh_that_finds_nothing_still_shows_and_then_ends() {
    let (base_url, _requests) = refusing_server();
    let (config, id) = account("refused", &base_url);
    let app = boot!(new_accounts, "requested-refresh-nothing", config);
    wait_for("the launch's refusal", || {
        app.connectivity()
            .signin_expired_accounts
            .contains(&id.as_str().to_owned())
    });

    app.dispatch(Intent::RefreshMail);
    assert_eq!(running(&app), (true, false, false), "up from the press");
    wait_long("the refresh to end", Duration::from_secs(20), || {
        running(&app) == (false, false, false)
    });
}
