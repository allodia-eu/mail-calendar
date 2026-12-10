//! Whether an account offers rules is asked when something first needs it, once, off the page's
//! queue (`docs/mail-rules.md`, rule 24).

use std::sync::Arc;

use engine_api::AccountId;
use mailcal_viewmodel::rules::RulesListState;

use super::{RulesIntent, act, fixture, rule};
use crate::{
    Surface,
    tests_fakes::{FakeRules, sieve_vocabulary},
};

fn sieve() -> AccountId {
    AccountId::try_from("sieve").unwrap()
}

fn rules() -> Arc<FakeRules> {
    FakeRules::new(vec![rule("news")], sieve_vocabulary())
}

#[tokio::test]
async fn nothing_is_asked_when_an_account_connects() {
    let rules = rules();
    let (app, _) = fixture(&rules);
    app.rules_account_changed(&sieve());
    app.run_offer_asks().await;
    assert_eq!(rules.held().asks, 0);
}

#[tokio::test]
async fn the_first_need_asks_once_and_the_answer_is_kept() {
    let rules = rules();
    let (app, surfaces) = fixture(&rules);
    assert!(
        !app.rules_offered("sieve"),
        "unanswered leaves the item out"
    );
    // A second need while the ask is on its way starts nothing.
    assert!(!app.rules_offered("sieve"));
    app.run_offer_asks().await;
    assert_eq!(rules.held().asks, 1);
    assert!(surfaces.lock().unwrap().contains(&Surface::Reading));

    assert!(app.rules_offered("sieve"));
    app.run_offer_asks().await;
    assert_eq!(rules.held().asks, 1, "the kept answer is reused");
}

#[tokio::test]
async fn the_page_learned_answer_is_reused() {
    let rules = rules();
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    let asked = rules.held().asks;
    assert!(app.rules_offered("sieve"));
    app.run_offer_asks().await;
    assert_eq!(rules.held().asks, asked);
}

#[tokio::test]
async fn a_change_of_uses_drops_the_answer_and_one_on_its_way() {
    let rules = rules();
    let (app, _) = fixture(&rules);
    assert!(!app.rules_offered("sieve"));
    app.run_offer_asks().await;
    assert!(app.rules_offered("sieve"));

    app.rules_account_changed(&sieve());
    assert!(!app.rules_offered("sieve"), "dropped, and asked again");
    app.run_offer_asks().await;
    assert_eq!(rules.held().asks, 2);
    assert!(app.rules_offered("sieve"));

    // An ask that was on its way when the uses changed brings nothing.
    app.rules_account_changed(&sieve());
    assert!(!app.rules_offered("sieve"));
    let pending = app.run_offer_asks();
    app.rules_account_changed(&sieve());
    pending.await;
    assert!(!app.rules_offered("sieve"));
}

#[tokio::test]
async fn a_slow_ask_delays_no_read() {
    let rules = rules();
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    rules.held().slow_next = Some(Arc::clone(&gate));
    let (app, _) = fixture(&rules);
    assert!(!app.rules_offered("sieve"));

    let ask = app.run_offer_asks();
    let meanwhile = async {
        act(&app, RulesIntent::Opened).await;
        let page = app.rules_page();
        assert_eq!(
            page.rules.len(),
            1,
            "the read finished with the ask still held"
        );
        assert_eq!(page.state, RulesListState::Listed);
        gate.add_permits(1);
    };
    tokio::join!(ask, meanwhile);
}

#[tokio::test]
async fn opening_a_folder_asks_once_for_its_account_and_connecting_asks_nothing() {
    let rules = rules();
    let (app, _) = fixture(&rules);
    app.rules_account_changed(&sieve());
    app.run_offer_asks().await;
    assert_eq!(rules.held().asks, 0, "connect alone asks nothing");

    let folder = crate::FolderRef {
        account: sieve(),
        key: "a".to_owned(),
    };
    app.dispatch(crate::Intent::SelectFolder { folder }).await;
    // The list pulled meanwhile starts nothing more.
    let _ = app.mailbox_list();
    app.run_offer_asks().await;
    assert_eq!(rules.held().asks, 1);
    assert!(app.rules_offered("sieve"));
}
