//! What an account whose sign-in cannot be renewed hears, and when its host is told to ask the
//! person: the engine's schedule as this app reads it, on a clock the test moves.

use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use async_trait::async_trait;
use engine_provider::{
    Credential, CredentialProtocol, CredentialRequest, CredentialSource, Origin,
};
use mailcal_oauth::GrantedScopes;
use tempfile::TempDir;

use super::{
    test_support::{
        HandClock, dead_grant_token_endpoint, exchanged, flaky_token_endpoint, form_value,
        source_at, source_sharing, token_endpoint, unique_account,
    },
    *,
};
use crate::http_fake::Reply;

const REFUSED: &str = r#"{"error":"invalid_grant"}"#;
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;

/// What a host was told.
#[derive(Default)]
struct Told {
    rotated: Mutex<Vec<String>>,
    needed: AtomicUsize,
    renewed: Mutex<Vec<bool>>,
}

impl Told {
    fn needed(&self) -> bool {
        self.needed.load(Ordering::SeqCst) > 0
    }

    fn renewed(&self) -> Vec<bool> {
        self.renewed.lock().unwrap().clone()
    }
}

#[async_trait]
impl TokenSink for Told {
    async fn refresh_token_rotated(&self, _: &AccountId, _: SignInNumber, token: &str) {
        self.rotated.lock().unwrap().push(token.to_owned());
    }

    async fn scopes_granted(&self, _: &AccountId, _: SignInNumber, _: &GrantedScopes) {}

    async fn sign_in_needed(&self, _: &AccountId, _: SignInNumber) {
        self.needed.fetch_add(1, Ordering::SeqCst);
    }

    async fn sign_in_renewed(&self, _: &AccountId, _: SignInNumber, had_none: bool) {
        self.renewed.lock().unwrap().push(had_none);
    }
}

/// One account on one device, across its launches.
struct Device {
    dir: TempDir,
    clock: Arc<HandClock>,
    account: AccountId,
    endpoint: String,
}

impl Device {
    fn with(endpoint: String) -> Self {
        Self {
            dir: TempDir::new().expect("a directory"),
            clock: HandClock::new(),
            account: unique_account(),
            endpoint,
        }
    }

    /// The account as a launch opens it, stored with `token`.
    fn launch(&self, token: &str) -> (Arc<GraphTokenSource>, Arc<Told>) {
        let credential = SignInCredential::stored_on(self.clock.clone(), token.to_owned());
        credential.restored(Some(&RefreshStates::of(self.dir.path())), &self.account);
        self.open(credential)
    }

    /// One core over `credential`.
    fn open(&self, credential: SignInCredential) -> (Arc<GraphTokenSource>, Arc<Told>) {
        let told = Arc::new(Told::default());
        let (account, sink) = (
            self.account.clone(),
            Arc::clone(&told) as Arc<dyn TokenSink>,
        );
        let source = source_sharing(credential, account, self.endpoint.clone(), Some(sink));
        (source, told)
    }

    /// Lets `seconds` pass, for the schedule and for the task that asks again by itself.
    async fn pass(&self, seconds: u64) {
        // The task has to be asleep before the clock is moved past its wait.
        tokio::task::yield_now().await;
        self.clock.pass(seconds);
        tokio::time::pause();
        tokio::time::advance(std::time::Duration::from_secs(seconds + 2)).await;
        tokio::time::resume();
    }
}

/// A token endpoint answering what `answer` holds: an error body, or a token when it is empty.
fn endpoint_saying(answer: &Arc<Mutex<&'static str>>) -> (String, Arc<AtomicUsize>) {
    let answer = Arc::clone(answer);
    token_endpoint(move |_| match *answer.lock().unwrap() {
        "" => Reply::Json(
            r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT"}"#.to_owned(),
        ),
        error => Reply::Status("400 Bad Request", error.to_owned()),
    })
}

/// Waits for `done`, which a task brings about over the network.
async fn eventually(done: impl Fn() -> bool, what: &str) {
    let waited = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while !done() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    });
    waited.await.unwrap_or_else(|_| panic!("{what}"));
}

fn waits(err: &AccountError) -> bool {
    matches!(err, AccountError::Graph(_))
}

/// Three refusals over an hour ask the person, two before a restart and one after it. A launch then
/// knows at once, tries once all the same, and a renewal takes the question back.
#[tokio::test]
async fn three_refusals_over_an_hour_ask_across_restarts_and_a_renewal_takes_it_back() {
    let answer = Arc::new(Mutex::new(REFUSED));
    let (endpoint, hits) = endpoint_saying(&answer);
    let device = Device::with(endpoint);

    let (source, told) = device.launch("rt");
    assert!(waits(&source.access_token().await.unwrap_err()));
    device.clock.pass(2 * MINUTE);
    assert!(waits(&source.access_token().await.unwrap_err()));
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    assert_eq!(source.sign_in_credential().standing(), GrantStanding::Waits);
    assert!(!told.needed());
    drop(source);

    device.clock.pass(HOUR);
    let (source, told) = device.launch("rt");
    let err = source.access_token().await.unwrap_err();
    assert!(matches!(err, AccountError::SigninRejected(_)), "{err:?}");
    assert!(told.needed());
    drop(source);

    *answer.lock().unwrap() = "";
    device.clock.pass(MINUTE);
    let (source, told) = device.launch("rt");
    assert_eq!(source.sign_in_credential().standing(), GrantStanding::Over);
    assert_eq!(source.access_token().await.unwrap(), "AT");
    assert_eq!(
        source.sign_in_credential().standing(),
        GrantStanding::Renews
    );
    assert_eq!((told.needed(), told.renewed()), (false, vec![true]));
    assert_eq!(hits.load(Ordering::SeqCst), 4);
}

/// The engine forgets its count of refusals a week after the last. The question stands all the
/// same, across launches, until a renewal answers it or the person signs in again.
#[tokio::test]
async fn a_question_stands_however_long_the_app_stayed_closed() {
    let answer = Arc::new(Mutex::new(REFUSED));
    let (endpoint, _) = endpoint_saying(&answer);
    let device = Device::with(endpoint);
    let (source, _) = device.launch("rt");
    for wait in [2 * MINUTE, HOUR, 8 * 24 * HOUR] {
        source.access_token().await.unwrap_err();
        device.clock.pass(wait);
    }
    drop(source);

    for _ in 0..2 {
        let (source, told) = device.launch("rt");
        let err = source.access_token().await.unwrap_err();
        assert!(matches!(err, AccountError::SigninRejected(_)), "{err:?}");
        assert_eq!(source.sign_in_credential().standing(), GrantStanding::Over);
        assert!(told.needed());
        device.clock.pass(8 * 24 * HOUR);
    }

    *answer.lock().unwrap() = "";
    let (source, told) = device.launch("rt");
    assert_eq!(source.access_token().await.unwrap(), "AT");
    assert_eq!(told.renewed(), [true]);
    // Nothing of it is left for the next refusal to add to.
    *answer.lock().unwrap() = REFUSED;
    device.clock.pass(2 * HOUR);
    assert!(waits(&source.access_token().await.unwrap_err()));
    assert_eq!(source.sign_in_credential().standing(), GrantStanding::Waits);
}

/// The engine would have the person sign in again after a day of errors, and then at the first
/// refusal. A new sign-in may mend neither, so the account has trouble connecting.
#[tokio::test]
async fn a_day_of_errors_and_one_refusal_after_it_ask_nobody() {
    let answer = Arc::new(Mutex::new(r#"{"error":"invalid_client"}"#));
    let (endpoint, _) = endpoint_saying(&answer);
    let device = Device::with(endpoint);
    let (source, told) = device.launch("rt");
    for _ in 0..26 {
        assert!(waits(&source.access_token().await.unwrap_err()));
        device.clock.pass(HOUR);
    }
    *answer.lock().unwrap() = REFUSED;
    let err = source.access_token().await.unwrap_err();
    assert!(waits(&err), "{err:?}");
    assert_eq!(source.sign_in_credential().standing(), GrantStanding::Waits);
    assert!(!told.needed());
}

/// Nobody is asked while the access token there is still works.
#[tokio::test]
async fn refusals_ask_nobody_while_an_access_token_works() {
    let (endpoint, hits) = dead_grant_token_endpoint();
    let device = Device::with(endpoint);
    let (source, told) = device.launch("rt");
    source.seed_access_token(
        "AT-OLD".to_owned(),
        time::OffsetDateTime::now_utc() + time::Duration::hours(10),
    );
    device.clock.pass(8 * HOUR);
    for _ in 0..4 {
        assert_eq!(source.access_token().await.unwrap(), "AT-OLD");
        source.finish().await;
        device.clock.pass(25 * MINUTE);
    }
    assert!(hits.load(Ordering::SeqCst) >= 3);
    assert_eq!(
        source.sign_in_credential().standing(),
        GrantStanding::Renews
    );
    assert!(!told.needed());

    device.clock.pass(HOUR);
    let err = source.access_token().await.unwrap_err();
    assert!(matches!(err, AccountError::SigninRejected(_)), "{err:?}");
    assert!(told.needed());
}

/// Whoever is signing in hears of a refusal at once: no account has the sign-in yet, so there is
/// nothing to wait with.
#[tokio::test]
async fn a_refusal_of_a_sign_in_being_tried_is_said_at_once() {
    let (endpoint, _) = dead_grant_token_endpoint();
    let source = source_at(endpoint, None);
    let err = source.access_token().await.unwrap_err();
    assert!(matches!(err, AccountError::SigninRejected(_)), "{err:?}");
}

/// A request without an answer may have been processed. The same refresh token is presented again,
/// seconds later and after a restart, and it counts as no refusal.
#[tokio::test]
async fn a_lost_answer_is_asked_for_again_with_the_same_token_and_is_no_refusal() {
    let presented = Arc::new(Mutex::new(Vec::new()));
    let (seen, mut asked) = (Arc::clone(&presented), 0);
    let (endpoint, _) = token_endpoint(move |request| {
        let token = form_value(&request.body, "refresh_token").unwrap_or_default();
        seen.lock().unwrap().push(token);
        asked += 1;
        // The engine repeats an unanswered request at once, before its first wait.
        if asked <= 2 {
            Reply::HangUp
        } else {
            Reply::Json(
                r#"{"token_type":"Bearer","expires_in":3600,"access_token":"AT","refresh_token":"rt-2"}"#
                    .to_owned(),
            )
        }
    });
    let device = Device::with(endpoint);
    let (source, told) = device.launch("rt-1");
    assert!(waits(&source.access_token().await.unwrap_err()));
    let credential = source.sign_in_credential();
    assert_eq!(credential.standing(), GrantStanding::Renews);
    assert!(!credential.record().was_refused());
    drop(source);
    assert!(!told.needed());

    device.clock.pass(20);
    let (source, told) = device.launch("rt-1");
    assert_eq!(source.access_token().await.unwrap(), "AT");
    assert_eq!(*presented.lock().unwrap(), ["rt-1"; 3]);
    assert_eq!(*told.rotated.lock().unwrap(), ["rt-2"]);
}

/// Whatever keeps an account without a token, it is asked for again with nobody asking for it, and
/// the host is told that it was without one.
#[tokio::test]
async fn a_token_is_asked_for_again_by_itself_and_the_renewal_is_told() {
    for (error, wait) in [
        (REFUSED, MINUTE),
        (r#"{"error":"invalid_grant","temporary":true}"#, MINUTE),
        (r#"{"error":"invalid_client"}"#, 10 * MINUTE),
    ] {
        let answer = Arc::new(Mutex::new(error));
        let (endpoint, hits) = endpoint_saying(&answer);
        let device = Device::with(endpoint);
        let (source, told) = device.launch("rt");
        assert!(waits(&source.access_token().await.unwrap_err()), "{error}");
        *answer.lock().unwrap() = "";

        device.pass(wait).await;
        eventually(|| !told.renewed().is_empty(), "it was never asked for").await;

        assert_eq!(told.renewed(), [true], "{error}");
        assert_eq!(source.access_token().await.unwrap(), "AT");
        assert_eq!(hits.load(Ordering::SeqCst), 2, "{error}");
    }
}

/// Two cores share a sign-in, and the last refusal answers a request of only one of them. The other
/// hears of the question at its own next try.
#[tokio::test]
async fn a_core_hears_of_the_question_another_ones_refusal_raised() {
    let (endpoint, _) = dead_grant_token_endpoint();
    let device = Device::with(endpoint);
    let (first, waiting) = device.launch("rt");
    let (second, asking) = device.open(first.sign_in_credential());
    assert!(first.access_token().await.is_err());
    device.clock.pass(MINUTE);
    assert!(second.access_token().await.is_err());
    device.clock.pass(HOUR);
    assert!(second.access_token().await.is_err());
    assert!(asking.needed());
    assert!(!waiting.needed());

    device.pass(MINUTE).await;
    eventually(|| waiting.needed(), "the first core was never told").await;
}

/// A device without a network says nothing about the sign-in: nothing is counted, and the launch's
/// own try is still to come.
#[tokio::test]
async fn without_a_network_nothing_is_counted_and_no_task_is_left_asking() {
    let device = Device::with(super::test_support::refused_token_endpoint());
    let (source, told) = device.launch("rt");
    assert!(waits(&source.access_token().await.unwrap_err()));
    assert_eq!(
        source.sign_in_credential().standing(),
        GrantStanding::Renews
    );
    assert!(!source.retrying.load(Ordering::SeqCst));
    assert!(!source.started.load(Ordering::SeqCst));
    assert!(!told.needed());
}

/// A server that refuses a new token is not helped by a newer one, for two minutes; and with the
/// grant refused in between, the refusal is the provider's.
#[tokio::test]
async fn a_new_token_a_server_refuses_is_not_replaced_for_two_minutes() {
    let answer = Arc::new(Mutex::new(""));
    let (endpoint, hits) = endpoint_saying(&answer);
    let device = Device::with(endpoint);
    let (source, _) = device.launch("rt");
    let origin = Origin::new("imaps", "imap.example.net", 993);
    let request = CredentialRequest::new(CredentialProtocol::Imap, &origin);
    let refused = Credential::bearer_for("a@example.net", source.access_token().await.unwrap());

    assert!(source.replace(&refused, &request).await.unwrap().is_none());
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(
        source.sign_in_credential().standing(),
        GrantStanding::Renews
    );

    *answer.lock().unwrap() = REFUSED;
    device.clock.pass(2 * MINUTE + 1);
    source.replace(&refused, &request).await.unwrap_err();
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    source.replace(&refused, &request).await.unwrap_err();
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}

/// One server's refusal of a new token says nothing about the others, which go on with it at once.
/// Nobody accepting it, it is renewed at the first refusal after two minutes, and only the
/// provider's own refusals ask the person.
#[tokio::test]
async fn a_token_one_server_refuses_is_still_the_one_for_the_others() {
    let answer = Arc::new(Mutex::new(""));
    let (endpoint, hits) = endpoint_saying(&answer);
    let device = Device::with(endpoint);
    let (source, told) = device.launch("rt");
    let refusing = Origin::new("imaps", "imap.example.net", 993);
    let accepting = Origin::new("https", "dav.example.net", 443);
    let login = CredentialRequest::new(CredentialProtocol::Imap, &refusing);
    let other = CredentialRequest::new(CredentialProtocol::Http, &accepting);
    for renewals in 1..=3 {
        let refused = source.credential(&login).await.unwrap();
        for _ in 0..3 {
            assert!(source.replace(&refused, &login).await.unwrap().is_none());
            source.credential(&other).await.expect("the token there is");
        }
        assert_eq!(hits.load(Ordering::SeqCst), renewals);

        device.clock.pass(2 * MINUTE);
        // The endpoint answers the same token again, so there is no other to present.
        assert!(source.replace(&refused, &login).await.unwrap().is_none());
    }
    assert!(!told.needed());

    *answer.lock().unwrap() = REFUSED;
    let refused = source.credential(&login).await.unwrap();
    for (wait, asked) in [(2 * MINUTE, false), (2 * MINUTE, false), (HOUR, true)] {
        device.clock.pass(wait);
        source.replace(&refused, &login).await.unwrap_err();
        assert_eq!(told.needed(), asked);
    }
}

/// A token in the last quarter of its life is handed out while the next is fetched. A process about
/// to end waits for that, and the host has the new refresh token by then.
#[tokio::test]
async fn a_process_about_to_end_waits_for_the_renewal_behind_its_back() {
    let (endpoint, hits) = super::test_support::ratcheting_token_endpoint("rt-1");
    let device = Device::with(endpoint);
    let (source, told) = device.launch("rt-1");
    source.finish().await;
    assert_eq!(hits.load(Ordering::SeqCst), 0, "finishing begins nothing");
    source.access_token().await.unwrap();
    device.clock.pass(50 * MINUTE);

    assert_eq!(source.access_token().await.unwrap(), "AT-1");
    source.finish().await;

    assert_eq!(*told.rotated.lock().unwrap(), ["rotated-1", "rotated-2"]);
    assert_eq!(told.renewed(), [false, false]);
    assert_eq!(source.access_token().await.unwrap(), "AT-2");
}

/// The process ended with the request out. The next launch has that on file, presents the same
/// token and waits out nothing.
#[tokio::test]
async fn a_request_cut_off_by_the_end_of_the_process_is_made_again_at_the_next_launch() {
    let (endpoint, hits) = flaky_token_endpoint(0);
    let device = Device::with(endpoint);
    let now = engine_oauth::Clock::now(&*device.clock).as_unix();
    let states = RefreshStates::of(device.dir.path());
    let cut_off = SignInNumber::next();
    states.keep(&device.account, cut_off);
    let sending = serde_json::json!({ "sending": { "tries": 1, "last": now } });
    let state = refresh_state::RefreshState::of(sending.as_object().unwrap());
    let token = Secret::new("rt");
    states
        .store(&device.account, cut_off, &token, state)
        .unwrap();

    device.clock.pass(5);
    let (source, told) = device.launch("rt");
    assert_eq!(source.access_token().await.unwrap(), "AT-OK");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert!(!told.needed());
}

/// Nothing of a sign-in before it holds off one a person has just completed.
#[tokio::test]
async fn a_new_sign_in_starts_with_nothing_known() {
    let (endpoint, hits) = dead_grant_token_endpoint();
    let device = Device::with(endpoint);
    let (source, _) = device.launch("rt");
    assert!(source.access_token().await.is_err());

    let issued = SignInCredential::issued_on(device.clock.clone(), &exchanged("rt", "AT-FRESH"));
    let (source, _) = device.open(issued.expect("a refresh token"));
    assert_eq!(source.access_token().await.unwrap(), "AT-FRESH");
    // A refresh this soon could answer the grant as it was before the consent.
    let minted = Secret::new("AT-FRESH");
    assert_eq!(source.access_token_replacing(&minted).await.unwrap(), None);
    assert_eq!(hits.load(Ordering::SeqCst), 1, "nothing needs renewing yet");

    // The same token given again: some providers do.
    let (source, _) = device.launch("rt");
    assert!(source.access_token().await.is_err());
    let again = SignInCredential::stored_on(device.clock.clone(), "rt".to_owned());
    again.signed_in(Some(&RefreshStates::of(device.dir.path())), &device.account);
    assert!(!again.record().is_waiting());
    let (next, _) = device.launch("rt");
    assert!(!next.sign_in_credential().record().is_waiting());
}
