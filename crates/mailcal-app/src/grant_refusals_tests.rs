//! When a refused grant is one to ask the person about, and what is kept of the refusals.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicI64, Ordering},
};

use engine_api::AccountId;
use mailcal_account::SignInRefusals;
use time::{Duration, OffsetDateTime};

use super::GrantRefusals;
use crate::{
    App, Intent,
    preferences_file::ScratchPreferences,
    tests_fakes::{FakeProvider, account, app_with_prefs},
};

const MINUTE: i64 = 60;

/// A clock the test moves, in minutes.
#[derive(Clone)]
struct TestClock(Arc<AtomicI64>);

impl TestClock {
    fn started() -> Self {
        Self(Arc::new(AtomicI64::new(30_000_000 * MINUTE)))
    }

    fn pass(&self, minutes: i64) {
        self.0.fetch_add(minutes * MINUTE, Ordering::SeqCst);
    }

    fn on(&self, refusals: GrantRefusals) -> GrantRefusals {
        let seconds = Arc::clone(&self.0);
        refusals.on_clock(move || {
            OffsetDateTime::UNIX_EPOCH + Duration::seconds(seconds.load(Ordering::SeqCst))
        })
    }
}

fn id(account: &str) -> AccountId {
    AccountId::try_from(account).unwrap()
}

/// An app over `providers`, each account's sign-in a grant of its own but for `shared`, which
/// `parent`'s opens, and `password`, which has none.
fn app_counting(
    accounts: Vec<(&str, FakeProvider)>,
    prefs: &ScratchPreferences,
    refusals: &Arc<GrantRefusals>,
) -> App<FakeProvider> {
    let accounts = accounts
        .into_iter()
        .map(|(id, provider)| account(id, provider))
        .collect();
    let app = app_with_prefs(accounts, prefs.path(), &Arc::new(Mutex::new(Vec::new())));
    app.count_refusals_in(Arc::clone(refusals), |id| match id {
        "password" => None,
        "shared" => Some("parent".to_owned()),
        own => Some(own.to_owned()),
    });
    app
}

#[test]
fn the_third_refusal_an_hour_after_the_first_is_the_one_to_ask_about() {
    let clock = TestClock::started();
    let refusals = clock.on(GrantRefusals::default());
    for wait in [0, 1, 10, 10, 10, 10, 10] {
        clock.pass(wait);
        assert!(!refusals.refused("a").ask);
        assert!(!refusals.ask(Some("a")));
    }
    clock.pass(9);
    assert!(refusals.refused("a").ask, "an hour after the first");
    assert!(refusals.ask(Some("a")));
    assert!(!refusals.ask(Some("b")), "another account's are its own");
}

#[test]
fn a_renewal_starts_the_count_again() {
    let clock = TestClock::started();
    let refusals = clock.on(GrantRefusals::default());
    refusals.refused("a");
    refusals.refused("a");
    clock.pass(120);
    assert!(refusals.forget("a"));
    assert!(!refusals.any("a"));
    assert!(!refusals.forget("a"));
    assert!(!refusals.refused("a").ask);
}

/// What a headless launch counts before there is an app to write it is written once there is.
#[test]
fn refusals_are_kept_across_launches_and_only_for_their_own_account() {
    let prefs = ScratchPreferences::empty();
    let clock = TestClock::started();
    let launch = || Arc::new(clock.on(GrantRefusals::stored_in(prefs.path())));
    let stored = || {
        mailcal_account::load_preferences(prefs.path())
            .sign_in_refusals
            .get("a")
            .copied()
    };

    let first = launch();
    first.refused("a");
    first.refused("b");
    assert_eq!(stored(), None, "nothing writes it yet");
    let app = app_counting(Vec::new(), &prefs, &first);
    app.settle_preferences();
    let first_at = clock.0.load(Ordering::SeqCst);
    assert_eq!(stored(), Some(SignInRefusals { count: 1, first_at }));

    clock.pass(30);
    let second = launch();
    let app = app_counting(Vec::new(), &prefs, &second);
    assert!(!second.refused("a").ask);
    app.settle_preferences();
    assert_eq!(stored(), Some(SignInRefusals { count: 2, first_at }));

    clock.pass(30);
    let third = launch();
    assert!(third.refused("a").ask, "before any app is there");
    let app = app_counting(Vec::new(), &prefs, &third);
    assert!(app.asks_to_sign_in(&id("a")));
    assert!(!app.asks_to_sign_in(&id("b")));

    third.forget("a");
    app.settle_preferences();
    assert_eq!(stored(), None);
    assert!(third.any("b"));
}

/// A refusal any pass meets goes through the one decision: until the grant itself was refused
/// often enough the account is one that cannot be reached, and then it is asked about. A
/// password, which only the person can replace, is asked about at once.
#[tokio::test]
async fn a_pass_that_is_refused_asks_only_once_the_grant_was_refused_often_enough() {
    let prefs = ScratchPreferences::empty();
    let clock = TestClock::started();
    let refusals = Arc::new(clock.on(GrantRefusals::default()));
    let refusing = || FakeProvider::new().refusing_signin();
    let app = app_counting(
        vec![
            ("parent", refusing()),
            ("shared", refusing()),
            ("password", refusing()),
        ],
        &prefs,
        &refusals,
    );

    // One pass that reaches nothing is not an outage yet; two are.
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::RefreshMail).await;
    let connectivity = app.connectivity();
    assert_eq!(connectivity.signin_expired_accounts, ["password"]);
    assert_eq!(connectivity.unreachable_accounts, ["parent", "shared"]);

    refusals.refused("parent");
    refusals.refused("parent");
    clock.pass(60);
    app.note_signin_expired(&id("parent"));
    app.dispatch(Intent::RefreshMail).await;
    assert_eq!(app.connectivity().signin_expired_accounts, ["password"]);

    refusals.refused("parent");
    app.dispatch(Intent::RefreshMail).await;
    let connectivity = app.connectivity();
    assert_eq!(
        connectivity.signin_expired_accounts,
        ["parent", "password", "shared"]
    );
    assert_eq!(connectivity.unreachable_accounts, [""; 0]);

    refusals.forget("parent");
    assert!(app.note_grant_renewed(&id("parent")));
    assert!(!app.note_grant_renewed(&id("parent")));
    assert_eq!(app.connectivity().signin_expired_accounts, ["password"]);
}

/// A new sign-in, and removing the account, take the refusals of the one before with them.
#[tokio::test]
async fn a_new_sign_in_forgets_the_refusals_of_the_one_before() {
    let prefs = ScratchPreferences::empty();
    let refusals = Arc::new(GrantRefusals::default());
    let app = app_counting(
        vec![("parent", FakeProvider::new()), ("b", FakeProvider::new())],
        &prefs,
        &refusals,
    );
    refusals.refused("parent");
    refusals.refused("b");
    app.clear_signin_expired(&id("shared"));
    assert!(refusals.any("parent"), "it is not the shared store's grant");
    app.clear_signin_expired(&id("parent"));
    assert!(!refusals.any("parent"));
    app.remove_account(&id("b")).await;
    assert!(!refusals.any("b"));
}
