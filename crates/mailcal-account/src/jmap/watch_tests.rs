//! A JMAP account's push stream over its credential source.

use std::sync::atomic::Ordering;

use engine_core::ids::SharedAccountId;
use engine_provider::WatchEvent;

use super::*;
use crate::{
    graph::test_support::{ratcheting_token_endpoint, source_with_a_token},
    jmap::fake_server::{FakeJmap, SHARED},
    load_jmap_str,
};

const MAIL_CHANGED: &str = "event: state\ndata: {\"@type\":\"StateChange\",\
    \"changed\":{\"a\":{\"Email\":\"s2\"}}}\n\n";
const CALENDAR_CHANGED: &str = "event: state\ndata: {\"@type\":\"StateChange\",\
    \"changed\":{\"a\":{\"CalendarEvent\":\"s2\"}}}\n\n";

fn oauth_account(base_url: &str) -> JmapAccountConfig {
    load_jmap_str(&format!(
        r#"
[jmap]
email = "you@example.net"
base_url = "{base_url}"

[jmap.oauth]
client_id = "client-abc"
refresh_token = "initial-refresh"
authorize_endpoint = "https://auth.example.net/authorize"
token_endpoint = "https://auth.example.net/token"
redirect_uri = "eu.allodia.mailcal://jmap-oauth"
scopes = ["offline_access"]
"#
    ))
    .unwrap()
}

fn password_account(base_url: &str) -> JmapAccountConfig {
    load_jmap_str(&format!(
        "[jmap]\nemail = \"you@example.net\"\nbase_url = \"{base_url}\"\npassword = \"pw\"\n"
    ))
    .unwrap()
}

/// The `Authorization` value of each request for the event stream.
fn streams(server: &FakeJmap) -> Vec<String> {
    server
        .seen()
        .into_iter()
        .filter(|seen| seen.path.starts_with("/events/"))
        .map(|seen| seen.authorization)
        .collect()
}

#[tokio::test]
async fn a_change_to_mail_wakes_the_watch_and_a_closed_stream_is_an_error() {
    let server = FakeJmap::start();
    server.stream(&format!("{CALENDAR_CHANGED}{MAIL_CHANGED}"));
    let mut watch = connect_jmap_watcher(&password_account(server.url()), None, None)
        .await
        .unwrap();

    // The calendar change is not one the watch names, so the first event is the mail one.
    assert!(matches!(watch.next().await, Ok(WatchEvent::Changed)));
    let closed = watch
        .next()
        .await
        .expect_err("the server closed the stream");
    assert_eq!(closed.class(), engine_core::error::FailureClass::Retryable);
    let path = server.seen().last().unwrap().path.clone();
    assert!(path.contains("Email,Mailbox"), "{path}");
}

#[tokio::test]
async fn every_connect_presents_the_token_current_then() {
    let server = FakeJmap::start();
    server.stream(MAIL_CHANGED);
    let (endpoint, minted) = ratcheting_token_endpoint("initial-refresh");
    let tokens = source_with_a_token(endpoint).await;
    let config = oauth_account(server.url());

    let mut first = connect_jmap_watcher(&config, Some(&tokens), None)
        .await
        .unwrap();
    assert!(matches!(first.next().await, Ok(WatchEvent::Changed)));
    // The token expires while the stream is up; the stream says nothing, it just ends.
    server.revoke("Bearer AT-1");
    let _ = first.next().await;
    let mut second = connect_jmap_watcher(&config, Some(&tokens), None)
        .await
        .expect("the reconnect is given a replacement");
    assert!(matches!(second.next().await, Ok(WatchEvent::Changed)));

    assert_eq!(
        streams(&server),
        ["Bearer AT-1", "Bearer AT-2"],
        "the first stream with the first token, the reconnect with the replacement"
    );
    assert_eq!(minted.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn an_oauth_account_without_a_token_source_has_nothing_to_present() {
    let server = FakeJmap::start();
    let Err(err) = connect_jmap_watcher(&oauth_account(server.url()), None, None).await else {
        panic!("connected without a credential");
    };
    assert!(matches!(err, AccountError::MissingCredential(_)), "{err:?}");
    assert_eq!(server.calls(), 0);
    assert_eq!(server.discoveries(), 0);
}

#[tokio::test]
async fn a_shared_mailbox_is_watched_through_the_owners_sign_in() {
    let server = FakeJmap::start();
    server.stream(MAIL_CHANGED);
    let handle = SharedAccountId::try_from(SHARED).unwrap();
    let mut watch = connect_jmap_watcher(&password_account(server.url()), None, Some(&handle))
        .await
        .unwrap();
    assert!(matches!(watch.next().await, Ok(WatchEvent::Changed)));
}
