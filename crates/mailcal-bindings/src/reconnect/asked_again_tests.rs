//! A dial asked for while one of the same account is under way, as switching a use asks for one,
//! follows that dial at once rather than waiting for the next refresh: the dial under way was
//! planned from what the account was before.
//!
//! Driven through the real constructor over a loopback server that holds each connection open on
//! request, counting them, so the assertion is on what the server sees.

use std::{
    io::Write,
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use super::signin_refused_tests::{account, boot, wait_for};
use crate::{
    Intent, LogLevel, MailcalApp,
    tests::{ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle},
};

/// A server that hangs up on every connection, or holds each open while told to.
struct HoldingServer {
    url: String,
    connections: Arc<AtomicUsize>,
    holding: Arc<AtomicBool>,
    held: Arc<Mutex<Vec<TcpStream>>>,
}

impl HoldingServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let addr = listener.local_addr().expect("the bound address");
        let server = Self {
            url: format!("http://{addr}"),
            connections: Arc::default(),
            holding: Arc::default(),
            held: Arc::default(),
        };
        let (connections, holding, held) = (
            Arc::clone(&server.connections),
            Arc::clone(&server.holding),
            Arc::clone(&server.held),
        );
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                connections.fetch_add(1, Ordering::SeqCst);
                if holding.load(Ordering::SeqCst) {
                    held.lock().unwrap().push(stream);
                }
            }
        });
        server
    }

    fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    fn hold(&self) {
        self.holding.store(true, Ordering::SeqCst);
    }

    /// Answers every connection held with a refusal of the credential it presented.
    fn refuse(&self) {
        for stream in self.held.lock().unwrap().iter_mut() {
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"mail\"\r\n\
                  Content-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
        self.release();
    }

    fn release(&self) {
        self.holding.store(false, Ordering::SeqCst);
        self.held.lock().unwrap().clear();
    }
}

#[test]
fn a_dial_asked_for_while_one_is_under_way_follows_it_at_once() {
    let server = HoldingServer::start();
    let (config, id) = account("held", &server.url);
    let app = boot!(new_accounts, "asked-again-redial", config);
    let id = id.as_str().to_owned();
    let settled = || {
        app.redialling.lock().unwrap().is_empty() && app.disconnected.lock().unwrap().contains(&id)
    };
    wait_for("the launch's outage", || {
        app.connectivity().unreachable_accounts.contains(&id) && settled()
    });
    // How many connections one dial makes, so the second dial below is told from the first.
    let before = server.connections();
    app.dispatch(Intent::RefreshMail);
    wait_for("a dial", || server.connections() > before && settled());
    std::thread::sleep(Duration::from_millis(300));
    let one_dial = server.connections() - before;

    server.hold();
    let before = server.connections();
    app.dispatch(Intent::RefreshMail);
    wait_for("a dial to be under way", || {
        server.connections() > before && app.redialling.lock().unwrap().contains_key(&id)
    });
    // What switching a use on or off does: queue the account and ask for a retry.
    app.disconnected.lock().unwrap().insert(id.clone());
    app.retry_connections();
    assert!(
        crate::retry::asked_again(&app.redialling, &id),
        "the dial under way was not told it is out of date",
    );

    server.release();
    wait_for("the dial asked for meanwhile", || {
        server.connections() >= before + 2 * one_dial && settled()
    });
}

/// The account is signed in again while a dial of the sign-in before waits for the server.
#[test]
fn a_dial_refused_after_a_new_sign_in_does_not_ask_for_another() {
    let server = HoldingServer::start();
    let (config, id) = account("replaced-mid-dial", &server.url);
    let app = boot!(new_accounts, "replaced-mid-dial", config);
    let name = id.as_str().to_owned();
    let settled = || app.redialling.lock().unwrap().is_empty();
    wait_for("the launch's outage", || {
        app.connectivity().unreachable_accounts.contains(&name) && settled()
    });

    server.hold();
    let before = server.connections();
    app.dispatch(Intent::RefreshMail);
    wait_for("a dial to be under way", || {
        server.connections() > before && app.redialling.lock().unwrap().contains_key(&name)
    });
    app.app.clear_signin_expired(&id);
    server.refuse();
    wait_for("the dial to end", settled);
    assert_eq!(
        app.connectivity().signin_expired_accounts,
        Vec::<String>::new()
    );
}

/// The grant is renewed while a dial waits for the server. That dial may have been told of the
/// refusal before, so once it has failed the account is dialled again; one renewed with no dial
/// under way is dialled then and there.
#[test]
fn a_grant_renewed_while_a_dial_is_under_way_is_dialled_again_after_it() {
    let server = HoldingServer::start();
    let (config, id) = account("renewed-mid-dial", &server.url);
    let app = boot!(new_accounts, "renewed-mid-dial", config);
    let name = id.as_str().to_owned();
    let settled = || {
        app.redialling.lock().unwrap().is_empty()
            && app.disconnected.lock().unwrap().contains(&name)
    };
    wait_for("the launch's outage", || {
        app.connectivity().unreachable_accounts.contains(&name) && settled()
    });
    let before = server.connections();
    app.dispatch(Intent::RefreshMail);
    wait_for("a dial", || server.connections() > before && settled());
    std::thread::sleep(Duration::from_millis(300));
    let one_dial = server.connections() - before;

    server.hold();
    let before = server.connections();
    app.dispatch(Intent::RefreshMail);
    wait_for("a dial to be under way", || {
        server.connections() > before && app.redialling.lock().unwrap().contains_key(&name)
    });
    app.restore(&name);
    assert!(app.registry.renewed_mid_dial().contains(&name));
    assert!(
        !crate::retry::asked_again(&app.redialling, &name),
        "a dial that used the renewed grant is not to be thrown away"
    );

    server.release();
    wait_for("the dial after it", || {
        server.connections() >= before + 2 * one_dial && settled()
    });
    assert!(app.registry.renewed_mid_dial().is_empty());

    let before = server.connections();
    app.restore(&name);
    wait_for("a dial at once", || {
        server.connections() > before && settled()
    });
}
