//! When a refused grant is one to ask the person about, and what is kept of the refusals.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicI64, Ordering},
};

use engine_api::AccountId;
use mailcal_account::GrantStanding;
use time::{Duration, OffsetDateTime};

use super::{AccountGrant, GrantRefusals};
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
        "shared" => Some(grant("parent", GrantStanding::Renews)),
        own => Some(grant(own, GrantStanding::Renews)),
    });
    app
}

/// `account`'s grant, standing so with its provider.
fn grant(account: &str, standing: GrantStanding) -> AccountGrant {
    AccountGrant {
        account: account.to_owned(),
        standing,
    }
}

/// What the provider makes of the grant and what a server makes of its tokens are two counts:
/// either asks alone, and neither adds to the other.
#[test]
fn the_grant_and_its_tokens_each_ask_by_themselves() {
    use GrantStanding::{Over, Renews, Waits};
    let clock = TestClock::started();
    let refusals = clock.on(GrantRefusals::default());

    // The grant alone.
    assert!(!refusals.ask(Some(&grant("a", Renews))));
    assert!(!refusals.ask(Some(&grant("a", Waits))));
    assert!(refusals.ask(Some(&grant("a", Over))));

    // Two refusals of each, over more than an hour, are not three of either.
    assert!(!refusals.refused_by_a_server(Some(&grant("a", Waits))));
    clock.pass(61);
    assert!(!refusals.refused_by_a_server(Some(&grant("a", Waits))));

    // A refusal met once the grant is over is about the grant, and is not the token's third.
    clock.pass(10);
    assert!(refusals.refused_by_a_server(Some(&grant("a", Over))));
    assert!(
        !refusals.ask(Some(&grant("a", Renews))),
        "the grant works again"
    );

    // The tokens alone, and another account's are its own.
    assert!(refusals.refused_by_a_server(Some(&grant("a", Renews))));
    assert!(refusals.ask(Some(&grant("a", Renews))));
    assert!(!refusals.ask(Some(&grant("b", Renews))));
    assert!(refusals.ask(None), "a password is the person's to replace");
}

/// Two accounts refused at once, on threads of their own, lose none of each other's refusals.
#[test]
fn two_accounts_counting_at_once_keep_every_refusal() {
    let prefs = ScratchPreferences::empty();
    // Each refusal comes ten minutes after the last, whichever account's that was.
    let clock = TestClock::started();
    let ticking = clock.clone();
    let refusals = GrantRefusals::stored_in(prefs.path()).on_clock(move || {
        let minutes = ticking.0.fetch_add(MINUTE, Ordering::SeqCst) / MINUTE;
        OffsetDateTime::UNIX_EPOCH + Duration::minutes(minutes * 10)
    });
    let refusals = Arc::new(refusals);
    let app = app_counting(Vec::new(), &prefs, &refusals);
    std::thread::scope(|scope| {
        for account in ["a", "b"] {
            let refusals = &refusals;
            scope.spawn(move || {
                for _ in 0..2 {
                    refusals.refused_by_a_server(Some(&grant(account, GrantStanding::Renews)));
                }
            });
        }
    });
    app.settle_preferences();
    let stored = mailcal_account::load_preferences(prefs.path()).sign_in_refusals;
    assert_eq!((stored["a"].tokens.count, stored["b"].tokens.count), (2, 2));
}

/// What a headless launch counts before there is an app to write it is written once there is.
#[test]
fn refusals_are_kept_across_launches_and_only_for_their_own_account() {
    let prefs = ScratchPreferences::empty();
    let clock = TestClock::started();
    let launch = || Arc::new(clock.on(GrantRefusals::stored_in(prefs.path())));
    let refused = |refusals: &GrantRefusals, account: &str| {
        refusals.refused_by_a_server(Some(&grant(account, GrantStanding::Renews)))
    };
    let stored = || {
        mailcal_account::load_preferences(prefs.path())
            .sign_in_refusals
            .get("a")
            .map(|refusals| (refusals.tokens.count, refusals.tokens.first_at))
    };

    let first = launch();
    refused(&first, "a");
    refused(&first, "b");
    assert_eq!(stored(), None, "nothing writes it yet");
    let app = app_counting(Vec::new(), &prefs, &first);
    app.settle_preferences();
    let first_at = clock.0.load(Ordering::SeqCst);
    assert_eq!(stored(), Some((1, first_at)));

    clock.pass(30);
    let second = launch();
    let app = app_counting(Vec::new(), &prefs, &second);
    assert!(!refused(&second, "a"));
    app.settle_preferences();
    assert_eq!(stored(), Some((2, first_at)));

    clock.pass(30);
    let third = launch();
    assert!(refused(&third, "a"), "before any app is there");
    let app = app_counting(Vec::new(), &prefs, &third);
    assert!(app.asks_to_sign_in(&id("a")));
    assert!(!app.asks_to_sign_in(&id("b")));

    third.forget("a");
    app.settle_preferences();
    assert_eq!(stored(), None);
    assert!(
        mailcal_account::load_preferences(prefs.path())
            .sign_in_refusals
            .contains_key("b")
    );
}

/// A refusal any pass meets goes through the one decision: until there were enough the account is
/// one that cannot be reached, and then it is asked about, with the shared stores its grant opens.
/// A password, which only the person can replace, is asked about at once.
#[tokio::test]
async fn a_pass_that_is_refused_asks_only_once_there_were_refusals_enough() {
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

    // Each pass refuses the token once per folder and store, and is one refusal.
    for minutes in [0, 1, 10, 38] {
        clock.pass(minutes);
        app.dispatch(Intent::RefreshMail).await;
        assert_eq!(app.connectivity().signin_expired_accounts, ["password"]);
        app.note_signin_expired(&id("parent"));
        assert_eq!(app.connectivity().signin_expired_accounts, ["password"]);
    }
    assert_eq!(
        app.connectivity().unreachable_accounts,
        ["parent", "shared"]
    );

    clock.pass(11);
    app.dispatch(Intent::RefreshMail).await;
    let connectivity = app.connectivity();
    assert_eq!(
        connectivity.signin_expired_accounts,
        ["parent", "password", "shared"]
    );
    assert_eq!(connectivity.unreachable_accounts, [""; 0]);

    // The next token is renewed as the last was, and refused as the last was.
    assert!(!app.note_grant_renewed(&id("parent")));
    refusals.forget("parent");
    assert!(app.note_grant_renewed(&id("parent")));
    assert!(!app.note_grant_renewed(&id("parent")));
    assert_eq!(app.connectivity().signin_expired_accounts, ["password"]);
}

/// A server that takes a token ends the refusals of those before it, so an hour of refusals with
/// a working pass in it asks nobody.
#[tokio::test]
async fn a_pass_the_server_accepts_ends_the_refusals_of_the_tokens_before_it() {
    let prefs = ScratchPreferences::empty();
    let clock = TestClock::started();
    let refusals = Arc::new(clock.on(GrantRefusals::default()));
    let app = app_counting(
        vec![
            ("parent", FakeProvider::new()),
            ("shared", FakeProvider::new().refusing_signin()),
        ],
        &prefs,
        &refusals,
    );
    app.note_server_refusal(&id("parent"));
    clock.pass(10);
    app.note_server_refusal(&id("parent"));
    assert!(app.refused_by_its_server(&id("parent")));

    app.dispatch(Intent::RefreshMail).await;
    assert!(!app.waits_for_its_grant(&id("parent")));
    assert!(
        app.waits_for_its_grant(&id("shared")),
        "what a shared store's server refuses holds back that store alone"
    );
    clock.pass(50);
    assert!(!app.note_server_refusal(&id("parent")));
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
    let tokens = |account: &str| {
        app.settle_preferences();
        mailcal_account::load_preferences(prefs.path())
            .sign_in_refusals
            .contains_key(account)
    };
    app.note_server_refusal(&id("parent"));
    app.note_server_refusal(&id("b"));
    app.clear_signin_expired(&id("shared"));
    assert!(tokens("parent"), "it is not the shared store's grant");
    app.clear_signin_expired(&id("parent"));
    assert!(!tokens("parent"));
    app.remove_account(&id("b")).await;
    assert!(!tokens("b"));
}
