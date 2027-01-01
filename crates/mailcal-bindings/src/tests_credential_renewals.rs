//! What is kept of a renewal as an app ends, and of what is known about one as an account is
//! signed in to again or removed.

use std::{io::Write, net::TcpListener};

use mailcal_account::GrantStanding;

use super::{
    super::read_request, Arc, Device, Duration, MailcalApp, Ordering, account, mpsc, replacing,
    rotating_token_endpoint, tokens, wait_until, with_token,
};

/// A token endpoint that says when it was asked, and answers a moment later with a new token.
fn slow_token_endpoint() -> (String, mpsc::Receiver<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let url = format!("http://{}/token", listener.local_addr().expect("bound"));
    let (asked, was_asked) = mpsc::channel();
    std::thread::spawn(move || {
        for (at, stream) in listener.incoming().enumerate() {
            let Ok(mut stream) = stream else { continue };
            let _ = read_request(&mut stream);
            let _ = asked.send(());
            std::thread::sleep(Duration::from_millis(400));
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
    (url, was_asked)
}

/// The server has spent the old token by the time it answers, so whoever ends the app waits for the
/// answer and for the host's store to have it.
#[test]
fn every_end_waits_for_the_renewal_under_way() {
    type End = fn(Arc<MailcalApp>);
    let ends: [(&str, End); 3] = [
        ("closing", |app| assert!(app.store_unsaved_sign_ins())),
        ("dropped", drop),
        ("passed", |app| drop(app.run_background_sync(1))),
    ];
    for (name, end) in ends {
        let (endpoint, was_asked) = slow_token_endpoint();
        let (config, id) = account(&format!("renewal-{name}"), endpoint);
        let device = Device::new(&format!("renewal-{name}"));
        let app = device.worker(&config);
        was_asked.try_recv().expect("the dial asked for a token");
        let source = tokens(&app, &id);
        source.seed_access_token("expired".to_owned(), time::OffsetDateTime::UNIX_EPOCH);
        app.runtime
            .spawn(async move { source.access_token().await });
        was_asked
            .recv_timeout(Duration::from_secs(10))
            .expect("the source asks for the next");
        assert_eq!(device.stored_token(&id), "renewed-0", "{name}: too soon");

        end(app);

        assert_eq!(device.stored_token(&id), "renewed-1", "{name}");
    }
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
