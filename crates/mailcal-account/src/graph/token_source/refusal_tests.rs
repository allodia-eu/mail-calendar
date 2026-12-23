//! What a token source makes of a refresh token the server refused: the host decides whether the
//! person is asked, every caller hears the same, and the token is tried again until it is taken.

use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use async_trait::async_trait;
use mailcal_oauth::GrantedScopes;

use super::{
    failure::{FailureKind, MAYBE_PROCESSED_COOLDOWN},
    test_support::{
        dead_grant_token_endpoint, source_at, source_sharing, token_endpoint, unique_account,
    },
    *,
};
use crate::http_fake::Reply;

/// Waits, and does not ask.
const WAITS: RefusedGrant = RefusedGrant {
    ask: false,
    next_try: Duration::minutes(1),
};

/// A host that answers every refusal alike, and what it was told.
struct Host {
    answer: RefusedGrant,
    refused: AtomicUsize,
    needed: AtomicUsize,
    renewed: Mutex<Vec<bool>>,
}

impl Host {
    fn answering(answer: RefusedGrant) -> Arc<Self> {
        Arc::new(Self {
            answer,
            refused: AtomicUsize::new(0),
            needed: AtomicUsize::new(0),
            renewed: Mutex::default(),
        })
    }

    fn sink(self: &Arc<Self>) -> Arc<dyn TokenSink> {
        Arc::clone(self) as Arc<dyn TokenSink>
    }
}

#[async_trait]
impl TokenSink for Host {
    async fn refresh_token_rotated(&self, _: &AccountId, _: SignInNumber, _: &str) {}

    async fn scopes_granted(&self, _: &AccountId, _: SignInNumber, _: &GrantedScopes) {}

    async fn sign_in_refused(&self, _: &AccountId, _: SignInNumber) -> RefusedGrant {
        self.refused.fetch_add(1, Ordering::SeqCst);
        self.answer
    }

    async fn sign_in_needed(&self, _: &AccountId, _: SignInNumber) {
        self.needed.fetch_add(1, Ordering::SeqCst);
    }

    async fn sign_in_renewed(&self, _: &AccountId, _: SignInNumber, was_refused: bool) {
        self.renewed.lock().unwrap().push(was_refused);
    }
}

/// A token endpoint answering `400` with `body`, and how often it was asked.
fn refusing_with(body: &'static str) -> (String, Arc<AtomicUsize>) {
    token_endpoint(move |_| Reply::Status("400 Bad Request", body.to_owned()))
}

/// One refusal is counted once however many callers it is served to, and each of them hears what
/// the host decided: asked, or waiting.
#[tokio::test]
async fn a_refusal_is_told_once_and_every_caller_hears_what_the_host_decided() {
    for ask in [false, true] {
        let answer = RefusedGrant { ask, ..WAITS };
        let host = Host::answering(answer);
        let (endpoint, hits) = dead_grant_token_endpoint();
        let source = source_at(endpoint, Some(host.sink()));

        for _ in 0..4 {
            let err = source.access_token().await.unwrap_err();
            assert_eq!(
                matches!(err, AccountError::SigninRejected(_)),
                ask,
                "{err:?}"
            );
        }

        assert_eq!(hits.load(Ordering::SeqCst), 1, "asked the server again");
        assert_eq!(host.refused.load(Ordering::SeqCst), 1, "counted again");
        assert_eq!(
            source.last_failure(),
            Some((
                FailureKind::Refused(answer),
                answer.next_try.whole_seconds()
            )),
        );
    }
}

/// Neither a refusal the server calls temporary nor one of the scopes says anything about the
/// grant, so the host is not told and the account waits as after any refresh that did not work.
#[tokio::test]
async fn a_passing_refusal_and_a_refused_scope_are_not_refusals_of_the_grant() {
    for body in [
        r#"{"error":"invalid_grant","temporary":true}"#,
        r#"{"error":"invalid_scope"}"#,
        r#"{"error":"invalid_client"}"#,
    ] {
        let host = Host::answering(RefusedGrant::NOW);
        let (endpoint, _hits) = refusing_with(body);
        let source = source_at(endpoint, Some(host.sink()));

        let err = source.access_token().await.unwrap_err();

        assert!(matches!(err, AccountError::Graph(_)), "{body}: {err:?}");
        assert_eq!(host.refused.load(Ordering::SeqCst), 0, "{body}");
        assert_eq!(
            source.last_failure().map(|(_, seconds)| seconds),
            Some(MAYBE_PROCESSED_COOLDOWN.whole_seconds()),
        );
    }
}

/// With no host to count refusals, the person making the sign-in is told.
#[tokio::test]
async fn a_refusal_nobody_counts_is_said_at_once() {
    let (endpoint, _hits) = dead_grant_token_endpoint();
    let source = source_at(endpoint, None);
    let err = source.access_token().await.unwrap_err();
    assert!(matches!(err, AccountError::SigninRejected(_)), "{err:?}");
}

/// Lets `wait` pass, for the pause after a failure and for the task that tries again after it.
async fn pass(source: &GraphTokenSource, wait: Duration) {
    // The task has to be asleep before the clock is moved past its wait.
    tokio::task::yield_now().await;
    source.backdate_failure(wait);
    tokio::time::pause();
    tokio::time::advance(wait.unsigned_abs() + std::time::Duration::from_secs(2)).await;
    tokio::time::resume();
}

/// Waits for `done`, which the task that tries again brings about over the network.
async fn eventually(done: impl Fn() -> bool, what: &str) {
    let waited = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while !done() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    });
    waited.await.unwrap_or_else(|_| panic!("{what}"));
}

/// A token endpoint answering `400` with `body` the first `times` and a token after that.
fn refusing_for(times: usize, body: &'static str) -> (String, Arc<AtomicUsize>) {
    let mut asked = 0;
    token_endpoint(move |_| {
        asked += 1;
        if asked <= times {
            Reply::Status("400 Bad Request", body.to_owned())
        } else {
            Reply::Json(
                r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT"}"#.to_owned(),
            )
        }
    })
}

/// The refused token is tried again with nobody asking for it, and the renewal is told. One the
/// server refused for now is too, a minute later: that is the refusal it expects to take back.
#[tokio::test]
async fn a_refused_token_is_tried_again_by_itself_and_its_renewal_is_told() {
    for (body, wait) in [
        (r#"{"error":"invalid_grant"}"#, WAITS.next_try),
        (
            r#"{"error":"invalid_grant","temporary":true}"#,
            MAYBE_PROCESSED_COOLDOWN,
        ),
    ] {
        let host = Host::answering(WAITS);
        let (endpoint, hits) = refusing_for(1, body);
        let source = source_at(endpoint, Some(host.sink()));
        assert!(source.access_token().await.is_err());
        assert_eq!(hits.load(Ordering::SeqCst), 1, "{body}");

        pass(&source, wait).await;
        eventually(
            || !host.renewed.lock().unwrap().is_empty(),
            "the token was never tried again",
        )
        .await;

        assert_eq!(*host.renewed.lock().unwrap(), [true], "{body}");
        assert_eq!(source.access_token().await.unwrap(), "AT");
        assert!(source.last_failure().is_none());
    }
}

/// Two cores of one process share a sign-in, and the refusal that is one too many answers a
/// request of only one of them. The other hears that the person is asked at its own next try, or
/// it would go on showing an account that waits.
#[tokio::test]
async fn a_core_hears_of_the_question_another_ones_refusal_raised() {
    let (endpoint, hits) = refusing_with(r#"{"error":"invalid_grant"}"#);
    let credential = SignInCredential::new("initial-refresh".to_owned());
    let account = unique_account();
    let [waiting, asking] = [
        Host::answering(WAITS),
        Host::answering(RefusedGrant {
            ask: true,
            next_try: Duration::minutes(10),
        }),
    ];
    let [first, second] = [&waiting, &asking].map(|host| {
        source_sharing(
            credential.clone(),
            account.clone(),
            endpoint.clone(),
            Some(host.sink()),
        )
    });
    assert!(first.access_token().await.is_err());
    first.backdate_failure(WAITS.next_try);
    assert!(second.access_token().await.is_err());
    assert_eq!(asking.refused.load(Ordering::SeqCst), 1);

    pass(&first, Duration::seconds(60)).await;
    eventually(
        || waiting.needed.load(Ordering::SeqCst) == 1,
        "the first core was never told",
    )
    .await;
    assert_eq!(hits.load(Ordering::SeqCst), 2, "the pause was not kept");
    assert_eq!(waiting.refused.load(Ordering::SeqCst), 1, "counted twice");
}

/// Every refresh that works is told, so what the host counted before it can go; one that follows
/// no refusal says so.
#[tokio::test]
async fn an_ordinary_renewal_says_nothing_was_refused() {
    let host = Host::answering(WAITS);
    let (endpoint, _hits) = token_endpoint(|_| {
        Reply::Json(r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT"}"#.to_owned())
    });
    let source = source_at(endpoint, Some(host.sink()));
    source.access_token().await.unwrap();
    assert_eq!(*host.renewed.lock().unwrap(), [false]);
}

/// A failure timed later than now, by a clock that has since been put back, holds nothing off.
#[tokio::test]
async fn a_failure_in_the_future_is_over() {
    let host = Host::answering(WAITS);
    let (endpoint, hits) = dead_grant_token_endpoint();
    let source = source_at(endpoint, Some(host.sink()));
    assert!(source.access_token().await.is_err());

    source.backdate_failure(-Duration::hours(3));
    assert!(source.access_token().await.is_err());

    assert_eq!(hits.load(Ordering::SeqCst), 2);
}

/// Seeding the access token of a new sign-in ends the wait after a refusal: a person who has just
/// signed in does not go on looking at a mailbox that is not connected.
#[tokio::test]
async fn seeding_a_fresh_sign_in_clears_a_remembered_refusal() {
    let (endpoint, hits) = dead_grant_token_endpoint();
    let source = source_at(endpoint, None);
    assert!(source.access_token().await.is_err());
    assert!(source.last_failure().is_some());

    source.seed_access_token(
        "AT-FRESH".to_owned(),
        OffsetDateTime::now_utc() + Duration::hours(1),
    );

    assert_eq!(source.access_token().await.unwrap(), "AT-FRESH");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "nothing needs renewing yet");
    assert!(source.last_failure().is_none());
}
