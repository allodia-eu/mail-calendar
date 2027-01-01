//! What is kept of a renewal as an app ends, and of what is known about one as an account is
//! signed in to again or removed.

use std::{io::Write, net::TcpListener};

use mailcal_account::GrantStanding;

use super::{
    super::read_request, Arc, Device, Duration, MailcalApp, Ordering, account, mpsc, replacing,
    rotating_token_endpoint, tokens, wait_until, with_token,
};

/// A token endpoint that says which refresh token it was asked with, and answers with a new one a
/// moment after it is told to.
struct HeldEndpoint {
    url: String,
    asked: mpsc::Receiver<String>,
    answer: mpsc::Sender<()>,
}

impl HeldEndpoint {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let url = format!("http://{}/token", listener.local_addr().expect("bound"));
        let (asks, asked) = mpsc::channel();
        let (answer, told) = mpsc::channel();
        std::thread::spawn(move || {
            for (at, stream) in listener.incoming().enumerate() {
                let Ok(mut stream) = stream else { continue };
                let request = read_request(&mut stream);
                let token = request.split("refresh_token=").nth(1).unwrap_or_default();
                let token = token.split('&').next().unwrap_or_default().trim();
                if asks.send(token.to_owned()).is_err() || told.recv().is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
                let body = format!(
                    r#"{{"token_type":"Bearer","expires_in":3600,"access_token":"AT","refresh_token":"renewed-{at}"}}"#
                );
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Self { url, asked, answer }
    }

    fn answers_the_next(&self) {
        self.answer.send(()).expect("the endpoint is there");
    }

    fn was_asked_with(&self) -> String {
        let asked = self.asked.recv_timeout(Duration::from_secs(10));
        asked.expect("the endpoint is asked")
    }

    /// A core on `device` whose sign-in was renewed once, and is being renewed again.
    fn renewing(&self, device: &Device, config: &str, id: &str) -> Arc<MailcalApp> {
        self.answers_the_next();
        let app = device.worker(config);
        assert_eq!(self.was_asked_with(), "original-refresh");
        let source = tokens(&app, id);
        source.seed_access_token("expired".to_owned(), time::OffsetDateTime::UNIX_EPOCH);
        app.runtime
            .spawn(async move { source.access_token().await });
        assert_eq!(self.was_asked_with(), "renewed-0");
        assert_eq!(device.stored_token(id), "renewed-0");
        app
    }
}

/// The server has spent the old token by the time it answers, so whoever ends the app waits for the
/// answer and for the host's store to have it.
#[test]
fn every_end_waits_for_the_renewal_under_way() {
    type End = fn(&Arc<MailcalApp>);
    let ends: [(&str, End); 3] = [
        ("closing", |app| assert!(app.store_unsaved_sign_ins())),
        ("passed", |app| drop(app.run_background_sync(1))),
        ("released", |_| ()),
    ];
    for (name, end) in ends {
        let endpoint = HeldEndpoint::new();
        let (config, id) = account(&format!("renewal-{name}"), endpoint.url.clone());
        let device = Device::new(&format!("renewal-{name}"));
        let app = endpoint.renewing(&device, &config, &id);

        endpoint.answers_the_next();
        end(&app);
        if name == "released" {
            // A thread of the app's own can hold it a moment longer, and the core then ends there.
            super::gone(app);
        }

        assert_eq!(device.stored_token(&id), "renewed-1", "{name}");
    }
}

/// The wait has an end. What was not answered by then is asked for again at the next launch, with
/// the same refresh token.
#[test]
fn a_renewal_cut_off_by_the_end_of_the_core_is_made_again_at_the_next_launch() {
    let endpoint = HeldEndpoint::new();
    let (config, id) = account("renewal-cut-off", endpoint.url.clone());
    let device = Device::new("renewal-cut-off");
    let app = endpoint.renewing(&device, &config, &id);
    super::gone(app);
    assert_eq!(device.stored_token(&id), "renewed-0");

    // The one nobody waits for any more, and the next launch's.
    endpoint.answers_the_next();
    endpoint.answers_the_next();
    let _next = device.worker(&with_token(&config, "renewed-0"));

    assert_eq!(endpoint.was_asked_with(), "renewed-0");
    assert_eq!(device.stored_token(&id), "renewed-2");
}

/// Consent to a calendar at Microsoft brings a wider grant, and a refresh asked for too soon after
/// it can answer the old one. So the app goes on with the token the sign-in minted, nothing known
/// about the grant before it counts, and the next launch presents the new grant.
#[test]
fn a_wider_grant_starts_on_its_own_token_and_is_the_one_presented_from_then_on() {
    let (endpoint, refreshes) = rotating_token_endpoint("wider");
    let (config, id) = account("renewal-consent", endpoint);
    let device = Device::new("renewal-consent");
    let app = device.app(&config);
    let note = || std::fs::read_to_string(device.dir.join("sign-in-refresh.json"));
    let refused = wait_until(Duration::from_secs(10), || {
        note().is_ok_and(|note| note.contains("refusals"))
    });
    assert!(refused, "the grant before is refused");

    let wider = with_token(&config, "wider");
    let registered = replacing(&app, &wider);
    let soon = time::OffsetDateTime::now_utc() + time::Duration::hours(1);
    registered.seed_access_token("minted".to_owned(), soon);
    app.keep_registered(&registered).expect("kept");

    assert_eq!(note().expect("the file"), "{}");
    let grant = app.registry.grant_of(&id).expect("a grant");
    assert_eq!(grant.standing, GrantStanding::Renews);
    let source = tokens(&app, &id);
    let token = app
        .runtime
        .block_on(|| async move { source.access_token().await });
    assert_eq!(token.expect("a token"), "minted");
    assert_eq!(refreshes.load(Ordering::SeqCst), 0);
    assert_eq!(device.stored_token(&id), "wider");
    drop(registered);
    super::gone(app);

    let _next = device.worker(&wider);
    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(device.stored_token(&id), "rotated-1");
}

#[test]
fn removing_an_account_removes_what_is_known_about_renewing_it() {
    let (endpoint, _) = rotating_token_endpoint("another");
    let (config, id) = account("renewal-removed", endpoint);
    let device = Device::new("renewal-removed");
    let app = device.worker(&config);
    let note = || std::fs::read_to_string(device.dir.join("sign-in-refresh.json")).expect("read");
    assert!(note().contains("refusals"));
    app.remove_account(id).expect("removed");
    assert_eq!(note(), "{}");
}

/// A renewal that hangs as the app closes leaves the store time to take what it refused before.
#[test]
fn a_renewal_that_hangs_does_not_keep_a_refused_sign_in_from_its_last_offer() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let endpoint = format!("http://{}/token", listener.local_addr().expect("bound"));
    let (config, id) = account("renewal-hangs", endpoint);
    let config = with_token(&config, "t0");
    let device = Device::new("renewal-hangs");
    let app = device.app(&config);
    let (_request, _) = listener
        .accept()
        .expect("the dial asks, and is not answered");
    device.store.refuse_next(1);
    let account = engine_api::AccountId::try_from(id.as_str()).unwrap();
    let sign_in = app.registry.sign_in(&id);
    let sink = crate::token_sink::token_sink(&app.credential_store);
    app.runtime
        .block_on(|| async { sink.refresh_token_rotated(&account, sign_in, "t1").await });
    assert_eq!(device.store.stored(&id), None);

    assert!(app.store_unsaved_sign_ins());

    assert_eq!(device.stored_token(&id), "t1");
}
