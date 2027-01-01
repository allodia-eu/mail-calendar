use engine_api::{ConferenceService, MeetingRequest, MeetingService};
use engine_core::time::UtcDateTime;
use engine_provider::MeetingKey;

use super::{AccountZoom, ZoomConfig, address_at, load_zoom_str};
use crate::{
    Secret,
    graph::token_source::test_support::{mock_token_endpoint, source_at, source_with_a_token},
    http_fake::{self, Reply},
    tls::tls_with,
};

fn config() -> ZoomConfig {
    ZoomConfig {
        email: "Alice@Example.com".to_owned(),
        client_id: "zoom-client".to_owned(),
        redirect_uri: "http://127.0.0.1/zoom".to_owned(),
        refresh_token: Secret::new("refresh-token".to_owned()),
        sign_in_ended: false,
    }
}

#[test]
fn a_stored_grant_reads_back_as_it_was_written() {
    let stored = config().to_toml().unwrap();
    let read = load_zoom_str(&stored).unwrap();
    assert_eq!(read.email, "Alice@Example.com");
    assert_eq!(read.client_id, "zoom-client");
    assert_eq!(read.redirect_uri, "http://127.0.0.1/zoom");
    assert_eq!(read.refresh_token.expose(), "refresh-token");
}

#[test]
fn no_mail_account_entry_reads_as_a_zoom_grant() {
    for other in [
        "[google]\nemail = \"a@example.com\"\n",
        "[imap]\nhost = \"imap.example.com\"\n",
        "[allodia]\nemail = \"a@example.com\"\nrefresh_token = \"t\"\n",
    ] {
        assert!(load_zoom_str(other).is_err(), "{other}");
    }
}

#[test]
fn the_id_is_the_lowercased_address_under_zoom() {
    assert_eq!(
        config().account_id().unwrap().as_str(),
        "alice@example.com@zoom.us"
    );
    let mut empty = config();
    empty.email = "  ".to_owned();
    assert!(empty.account_id().is_err());
}

#[test]
fn the_grant_refreshes_at_zoom_without_a_secret_or_a_scope() {
    let provider = config().provider_config();
    assert_eq!(provider.token_endpoint, "https://zoom.us/oauth/token");
    assert_eq!(provider.client_secret, None);
    assert_eq!(provider.scopes, Vec::<String>::new());
}

#[test]
fn the_secret_stays_out_of_debug() {
    assert!(!format!("{:?}", config()).contains("refresh-token"));
}

fn request() -> MeetingRequest {
    MeetingRequest {
        key: MeetingKey::new("abcdefghijklmnopqrstuvwxyz").unwrap(),
        title: "Planning".to_owned(),
        start: UtcDateTime::new(2026, 12, 1, 9, 0, 0).unwrap(),
        end: UtcDateTime::new(2026, 12, 1, 10, 0, 0).unwrap(),
    }
}

/// Each request asks the account's source for the token, and one Zoom refused is replaced once
/// and the request sent again.
#[tokio::test]
async fn a_meeting_presents_the_current_token_and_replaces_a_refused_one() {
    let made = r#"{"id":85746065432,"join_url":"https://zoom.us/j/85746065432?pwd=abc.1","password":"462419"}"#;
    let (endpoint, minted) = mock_token_endpoint(vec![http_fake::minted(1), http_fake::minted(2)]);
    let (base, received) = http_fake::serve(http_fake::refused_then(made));
    let zoom = AccountZoom {
        tokens: source_with_a_token(endpoint).await,
        tls: tls_with(&[]).unwrap(),
        base,
    };
    assert_eq!(zoom.service(), ConferenceService::Zoom);

    let conference = zoom.create_meeting(&request()).await.unwrap();
    zoom.create_meeting(&request()).await.unwrap();

    assert_eq!(conference.service, Some(ConferenceService::Zoom));
    http_fake::assert_replaced_once(&received, &minted);
}

#[tokio::test]
async fn a_meeting_is_deleted_by_the_id_in_its_link() {
    let made = r#"{"id":85746065432,"join_url":"https://zoom.us/j/85746065432?pwd=abc.1"}"#;
    let (endpoint, _) = mock_token_endpoint(vec![http_fake::minted(1)]);
    let (base, received) = http_fake::serve(vec![
        Reply::Json(made.to_owned()),
        Reply::Status("204 No Content", String::new()),
    ]);
    let zoom = AccountZoom {
        tokens: source_at(endpoint, None),
        tls: tls_with(&[]).unwrap(),
        base,
    };

    let conference = zoom.create_meeting(&request()).await.unwrap();
    zoom.delete_meeting(&conference).await.unwrap();

    let seen = received.lock().unwrap();
    assert_eq!(seen[1].method, "DELETE");
    assert_eq!(seen[1].path, "/v2/meetings/85746065432");
}

#[tokio::test]
async fn sign_in_names_the_account_by_the_address_zoom_gives() {
    let (base, received) = http_fake::serve(vec![Reply::Json(
        r#"{"id":"u1","email":"alice@example.com"}"#.to_owned(),
    )]);
    assert_eq!(
        address_at(&base, "AT-1").await.unwrap(),
        "alice@example.com"
    );
    assert_eq!(http_fake::presented(&received), [http_fake::bearer(1)]);
}

#[tokio::test]
async fn a_refused_address_lookup_is_a_zoom_failure() {
    let (base, _) = http_fake::serve(vec![Reply::Status(
        "400 Bad Request",
        r#"{"code":4711,"message":"Invalid access token, does not contain scopes."}"#.to_owned(),
    )]);
    let err = address_at(&base, "AT-1").await.unwrap_err();
    assert!(matches!(err, crate::AccountError::Zoom(_)), "{err}");
}
