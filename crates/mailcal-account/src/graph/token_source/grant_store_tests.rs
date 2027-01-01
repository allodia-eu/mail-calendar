//! The engine's own [`Grant`] over the app's store, against a token endpoint on this machine.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use engine_oauth::{
    AddressPolicy, Grant, GrantError, Ports, SignInReason, Standing, TokenClient, TokenEndpoint,
};
use mailcal_oauth::GrantedScopes;
use serde_json::json;
use tempfile::TempDir;

use super::{
    super::test_support::{ratcheting_token_endpoint, source_for, token_endpoint, unique_account},
    *,
};
use crate::http_fake::Reply;

/// What a host is told, as one line each.
#[derive(Default)]
struct Told(Mutex<Vec<String>>);

#[async_trait]
impl TokenSink for Told {
    async fn refresh_token_rotated(&self, account: &AccountId, _: SignInNumber, token: &str) {
        self.0.lock().unwrap().push(format!("{account} {token}"));
    }

    async fn scopes_granted(&self, _: &AccountId, _: SignInNumber, _: &GrantedScopes) {}
}

/// One account of one data directory.
struct Setup {
    dir: TempDir,
    account: AccountId,
    told: Arc<Told>,
}

impl Setup {
    fn new() -> Self {
        Self {
            dir: TempDir::new().expect("a directory"),
            account: unique_account(),
            told: Arc::default(),
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("sign-in-refresh.json")
    }

    fn states(&self) -> Arc<RefreshStates> {
        RefreshStates::of(self.dir.path())
    }

    /// What a launch makes of a stored account with this refresh token.
    fn launched(&self, token: &str) -> Arc<SignInRecord> {
        let sign_in = SignInNumber::next();
        self.states().keep(&self.account, sign_in);
        let (states, account) = (self.states(), self.account.clone());
        SignInRecord::new(states, account, sign_in, &Secret::new(token))
    }

    fn store(&self, record: &Arc<SignInRecord>) -> SignInStore {
        SignInStore::new(Arc::clone(record), Some(self.told.clone()))
    }

    fn told(&self) -> Vec<String> {
        self.told.0.lock().unwrap().clone()
    }

    /// The grant one source of `record` keeps.
    fn grant(&self, record: &Arc<SignInRecord>, endpoint: &str) -> Grant {
        let ports = Ports::new(
            Arc::new(self.store(record)),
            Arc::clone(record) as Arc<dyn RefreshGuard>,
        );
        let tls = crate::tls::tls_with(&[]).expect("TLS");
        Grant::new(
            id(),
            TokenEndpoint::new(endpoint, "client").expect("an endpoint"),
            TokenClient::new(tls, crate::user_agent(), AddressPolicy::Any),
            ports,
        )
    }
}

fn id() -> GrantId {
    GrantId::new("the sign-in")
}

/// A record with `token`, and `more` members.
fn record(token: &str, more: &Value) -> Vec<u8> {
    let mut members = json!({ "v": 1, "generation": 1, "refresh_token": token });
    let more = more.as_object().expect("an object").clone();
    members.as_object_mut().expect("an object").extend(more);
    serde_json::to_vec(&members).expect("JSON")
}

fn sent() -> Value {
    json!({ "sending": { "tries": 1, "last": 7 } })
}

async fn write(store: &SignInStore, bytes: &[u8]) -> Result<(), PortError> {
    let decide = |_: Option<&[u8]>| Change::Write(bytes.to_vec());
    store.replace(&id(), &decide).await
}

async fn read(store: &SignInStore) -> Value {
    let bytes = store.read(&id()).await.expect("read").expect("a record");
    serde_json::from_slice(&bytes).expect("JSON")
}

#[tokio::test]
async fn a_refresh_notes_the_request_before_it_goes_out_and_clears_it_after() {
    let setup = Setup::new();
    let (file, noted) = (setup.file(), Arc::new(Mutex::new(String::new())));
    let seen = Arc::clone(&noted);
    let (endpoint, _) = token_endpoint(move |_| {
        *seen.lock().unwrap() = fs::read_to_string(&file).unwrap_or_default();
        Reply::Json(
            r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT-1","refresh_token":"rt-2"}"#
                .to_owned(),
        )
    });
    let launched = setup.launched("rt-1");
    let token = setup.grant(&launched, &endpoint).access_token().await;
    assert_eq!(token.expect("a token").secret().expose(), "AT-1");

    let noted = noted.lock().unwrap().clone();
    assert!(noted.contains("sending"), "{noted}");
    let after = fs::read_to_string(setup.file()).expect("the file");
    assert_eq!(after, "{}");
    for text in [noted, after, format!("{:?}", setup.store(&launched))] {
        assert!(!text.contains("rt-") && !text.contains("AT-"), "{text}");
    }
}

/// The document is the host's to write, from the one thing it is told: the release before this
/// one reads what it always did.
#[tokio::test]
async fn the_host_is_told_what_it_is_told_today() {
    let setup = Setup::new();
    let (endpoint, _) = ratcheting_token_endpoint("initial-refresh");
    let today = source_for(setup.account.clone(), endpoint, Some(setup.told.clone()));
    today.access_token().await.expect("a token");

    let (endpoint, _) = ratcheting_token_endpoint("initial-refresh");
    let grant = setup.grant(&setup.launched("initial-refresh"), &endpoint);
    grant.access_token().await.expect("a token");

    let told = setup.told();
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(told[0], told[1]);
}

#[tokio::test]
async fn two_cores_with_one_sign_in_send_one_request() {
    let setup = Setup::new();
    let (endpoint, hits) = ratcheting_token_endpoint("rt-1");
    let launched = setup.launched("rt-1");
    let (one, two) = (
        setup.grant(&launched, &endpoint),
        setup.grant(&launched, &endpoint),
    );
    let (one, two) = tokio::join!(one.access_token(), two.access_token());
    assert_eq!(one.expect("a token").secret().expose(), "AT-1");
    assert_eq!(two.expect("a token").secret().expose(), "AT-1");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn the_guard_has_one_holder_at_a_time() {
    let launched = Setup::new().launched("rt-1");
    let id = id();
    let held = launched.acquire(&id).await.expect("held");
    let mut waiting = launched.acquire(&id);
    assert!(futures::poll!(&mut waiting).is_pending());
    drop(held);
    waiting.await.expect("held");
}

#[tokio::test]
async fn a_question_survives_a_restart_and_a_new_token_ends_it() {
    let setup = Setup::new();
    let now = engine_oauth::Clock::now(&engine_oauth::SystemClock).as_unix();
    let refused = json!({
        "refusals": { "count": 3, "first": now - 4000, "last": now - 60 }, "notice": true,
    });
    let store = setup.store(&setup.launched("rt-1"));
    write(&store, &record("rt-1", &refused))
        .await
        .expect("stored");

    let grant = setup.grant(&setup.launched("rt-1"), "http://127.0.0.1:9/token");
    let standing = grant.standing().await.expect("read");
    assert!(
        matches!(standing, Standing::SignInAgain(SignInReason::Refused)),
        "{standing:?}"
    );
    let grant = setup.grant(&setup.launched("rt-2"), "http://127.0.0.1:9/token");
    let standing = grant.standing().await.expect("read");
    assert!(matches!(standing, Standing::Waiting { .. }), "{standing:?}");
}

#[tokio::test]
async fn without_a_file_to_note_it_in_nothing_is_sent() {
    let setup = Setup::new();
    fs::create_dir_all(setup.file().join("in the way")).expect("a directory");
    let (endpoint, hits) = ratcheting_token_endpoint("rt-1");
    let grant = setup.grant(&setup.launched("rt-1"), &endpoint);
    let result = grant.access_token().await;
    assert!(matches!(result, Err(GrantError::Store(_))), "{result:?}");
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    let standing = grant.standing().await.expect("read");
    assert!(matches!(standing, Standing::Waiting { .. }), "{standing:?}");
}

/// The host has the new token by then, and what the file says is about the one before it.
#[tokio::test]
async fn a_new_token_is_not_held_back_by_a_file_that_cannot_be_written() {
    let setup = Setup::new();
    let store = setup.store(&setup.launched("rt-1"));
    fs::create_dir_all(setup.file().join("in the way")).expect("a directory");
    let recovered = json!({ "recovered_at": 7 });
    write(&store, &record("rt-2", &recovered))
        .await
        .expect("stored");
    assert_eq!(read(&store).await["refresh_token"], "rt-2");
    assert_eq!(setup.told(), [format!("{} rt-2", setup.account)]);

    write(&store, &record("rt-2", &sent()))
        .await
        .expect_err("not stored");
    assert_eq!(
        read(&store).await["recovered_at"],
        7,
        "the record stays whole"
    );
}

/// A host that never answers: where a kill between its store and the file leaves things.
#[derive(Default)]
struct Silent(AtomicUsize);

#[async_trait]
impl TokenSink for Silent {
    async fn refresh_token_rotated(&self, _: &AccountId, _: SignInNumber, _: &str) {
        self.0.fetch_add(1, Ordering::SeqCst);
        std::future::pending::<()>().await;
    }

    async fn scopes_granted(&self, _: &AccountId, _: SignInNumber, _: &GrantedScopes) {}
}

#[tokio::test]
async fn the_host_has_the_new_token_before_the_file_knows_of_it() {
    let setup = Setup::new();
    let launched = setup.launched("rt-1");
    write(&setup.store(&launched), &record("rt-1", &sent()))
        .await
        .expect("stored");

    let host = Arc::new(Silent::default());
    let store = SignInStore::new(Arc::clone(&launched), Some(host.clone()));
    let next = record("rt-2", &json!({}));
    for times in 1..=2 {
        let mut writing = Box::pin(write(&store, &next));
        assert!(futures::poll!(&mut writing).is_pending());
        drop(writing);
        // Nothing has moved, so whoever asks again has the host told again.
        assert_eq!(host.0.load(Ordering::SeqCst), times);
        assert_eq!(read(&store).await["refresh_token"], "rt-1");
    }

    // The host stored it before the kill, or it did not.
    let stored = setup.store(&setup.launched("rt-2"));
    assert!(read(&stored).await.get("sending").is_none());
    let lost = setup.store(&setup.launched("rt-1"));
    assert_eq!(read(&lost).await["sending"], sent()["sending"]);
}

/// [`TokenSink`] has no word for a refusal. The token is the only one the server still takes, so
/// memory has it whatever the host's store said.
#[tokio::test]
async fn the_new_token_is_in_memory_whatever_the_host_made_of_it() {
    let setup = Setup::new();
    let store = SignInStore::new(setup.launched("rt-1"), None);
    write(&store, &record("rt-2", &json!({})))
        .await
        .expect("stored");
    assert_eq!(read(&store).await["refresh_token"], "rt-2");
}

#[tokio::test]
async fn an_access_token_stays_in_memory() {
    let setup = Setup::new();
    let store = setup.store(&setup.launched("rt-1"));
    let access = json!({
        "access_token": "AT-1", "obtained_at": 1, "expires_at": 2, "access_refused": true,
    });
    write(&store, &record("rt-1", &access))
        .await
        .expect("stored");
    assert_eq!(read(&store).await["access_token"], "AT-1");
    assert!(!setup.file().exists());
    let after = read(&setup.store(&setup.launched("rt-1"))).await;
    assert_eq!(
        after,
        json!({"v": 1, "generation": 1, "refresh_token": "rt-1"})
    );
}

/// A core that is asked while another stores decides again, by what is there by then.
#[tokio::test]
async fn a_change_is_decided_by_the_record_it_replaces() {
    let setup = Setup::new();
    let launched = setup.launched("rt-1");
    let store = setup.store(&launched);
    let asked = AtomicUsize::new(0);
    let decide = |seen: Option<&[u8]>| {
        if asked.fetch_add(1, Ordering::SeqCst) == 0 {
            *launched.bytes() = Some(record("rt-1", &json!({ "recovered_at": 7 })));
        }
        let mut members = members_of(seen.expect("a record")).expect("members");
        members.insert("notice".to_owned(), Value::Bool(true));
        Change::Write(serde_json::to_vec(&members).expect("JSON"))
    };
    store.replace(&id(), &decide).await.expect("stored");
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    let stored = read(&store).await;
    assert_eq!(
        (&stored["recovered_at"], &stored["notice"]),
        (&json!(7), &json!(true))
    );
}

#[tokio::test]
async fn state_the_engine_cannot_read_is_no_state() {
    let setup = Setup::new();
    let store = setup.store(&setup.launched("rt-1"));
    write(
        &store,
        &record("rt-1", &json!({ "sending": "yes", "notice": true })),
    )
    .await
    .expect("stored");
    let after = read(&setup.store(&setup.launched("rt-1"))).await;
    assert_eq!(
        after,
        json!({"v": 1, "generation": 1, "refresh_token": "rt-1"})
    );
}

#[tokio::test]
async fn signing_out_empties_the_record_and_removes_the_entry() {
    let setup = Setup::new();
    let store = setup.store(&setup.launched("rt-1"));
    write(&store, &record("rt-1", &sent()))
        .await
        .expect("stored");
    store.erase(&id()).await.expect("erased");
    store.erase(&id()).await.expect("erasing nothing");
    assert_eq!(store.read(&id()).await.expect("read"), None);
    assert_eq!(fs::read_to_string(setup.file()).expect("the file"), "{}");
}
