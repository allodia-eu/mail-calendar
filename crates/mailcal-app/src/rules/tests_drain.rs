//! One loop drains the work however often it is started, an account no longer used for mail takes
//! the work queued behind its recheck with it, an editor left open by its own write never takes a
//! twin for its rule, and focus stays with the account and the order it was handed back for.

use std::sync::Arc;

use engine_api::{AccountId, RuleFeature, TextOp, TextTest};
use mailcal_rules::mail_rules::RulesResult;

use super::{RulesIntent, act, editor::set_value, fixture, id, rule};
use crate::tests_fakes::{FakeProvider, FakeRules, account, sieve_vocabulary};

fn edit(index: usize, page: &mailcal_rules::mail_rules::RulesView) -> RulesIntent {
    RulesIntent::Edit {
        rule: id(page, index),
    }
}

#[tokio::test]
async fn a_held_save_and_a_second_start_never_run_two_jobs_at_once() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, edit(0, &app.rules_page())).await;
    act(&app, set_value(0, " ")).await;
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    rules.held().asking = Some(Arc::clone(&gate));
    app.rules_account_changed(&AccountId::try_from("sieve").unwrap());

    let first = app.run_rules();
    let meanwhile = async {
        while !matches!(
            app.rules_state().running,
            Some(super::super::Job::Recheck(_))
        ) {
            tokio::task::yield_now().await;
        }
        assert!(
            !app.rules_intent(RulesIntent::Save),
            "a held Save starts nothing"
        );
        app.rules_intent(set_value(0, "newsletter"));
        app.rules_intent(RulesIntent::Save);
        // Started again while the first loop waits in the recheck.
        app.run_rules().await;
        assert_eq!(rules.held().writes.len(), 0, "the second start ran nothing");
        assert!(
            matches!(
                app.rules_state().running,
                Some(super::super::Job::Recheck(_))
            ),
            "and left the first loop's job alone"
        );
        gate.add_permits(16);
    };
    tokio::join!(first, meanwhile);

    assert_eq!(
        rules.held().writes.len(),
        1,
        "the save ran once, after the recheck"
    );
    assert_eq!(app.rules_state().running, None);
}

#[tokio::test]
async fn a_save_queued_behind_a_recheck_that_finds_the_account_gone_is_dropped() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, edit(0, &app.rules_page())).await;
    act(&app, set_value(0, "newsletter")).await;
    let mut calendar_only = account("sieve", FakeProvider::new().with_rules(Arc::clone(&rules)));
    calendar_only.uses_mail = false;
    app.add_account_deferred(calendar_only).await;

    assert!(app.rules_intent(RulesIntent::Save));
    app.run_rules().await;

    assert_eq!(rules.held().writes.len(), 0);
    assert_eq!(
        app.rules_page().outcome.unwrap().result,
        RulesResult::AccountGone
    );
}

#[tokio::test]
async fn a_save_taken_up_after_its_account_stopped_being_used_for_mail_sends_nothing() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, edit(0, &app.rules_page())).await;
    act(&app, set_value(0, "newsletter")).await;
    assert!(app.rules_intent(RulesIntent::Save));
    // The account changes before the queued save is taken up, which queues its recheck after it.
    let mut calendar_only = account("sieve", FakeProvider::new().with_rules(Arc::clone(&rules)));
    calendar_only.uses_mail = false;
    app.add_account_deferred(calendar_only).await;

    app.run_rules().await;

    assert_eq!(rules.held().writes.len(), 0);
    assert_eq!(
        app.rules_page().outcome.unwrap().result,
        RulesResult::AccountGone
    );
}

#[tokio::test]
async fn an_editor_whose_own_write_left_out_one_of_two_twins_makes_its_rule_anew() {
    let rules = FakeRules::new(vec![rule("x"), rule("x")], sieve_vocabulary());
    rules.held().not_kept.push(0);
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, edit(0, &app.rules_page())).await;
    act(&app, set_value(0, "y")).await;

    act(&app, RulesIntent::Save).await;
    assert!(
        app.rule_editor().unwrap().is_new,
        "the survivor is the other twin"
    );
    act(&app, RulesIntent::Save).await;

    let held = rules.held();
    assert_eq!(held.rules.len(), 2, "added, the twin kept");
    let same = |kept: &engine_api::MailRule| super::super::model::same_rule(kept, &rule("x"));
    assert_eq!(
        held.rules.iter().filter(|kept| same(kept)).count(),
        1,
        "the twin kept as it was"
    );
}

#[tokio::test]
async fn focus_has_no_place_to_fall_back_to_where_the_account_keeps_no_order() {
    let mut approximated = rule("bank");
    if let engine_api::RuleBody::Typed(typed) = &mut approximated.body {
        typed.when = engine_api::Match::all(vec![engine_api::Condition::Header {
            field: engine_api::HeaderField::Subject,
            test: TextTest::new(TextOp::Words, vec!["bank statement".to_owned()]).unwrap(),
        }]);
    }
    let vocabulary = sieve_vocabulary().without(RuleFeature::Order);
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], vocabulary);
    rules.held().stored_as.push((1, approximated));
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, edit(1, &app.rules_page())).await;
    act(&app, set_value(0, "bank statement")).await;

    act(&app, RulesIntent::Save).await;

    assert_eq!(app.rule_editor(), None);
    assert_eq!(app.rules_page().focus_after_editor, None);
}

#[tokio::test]
async fn focus_handed_back_is_dropped_once_an_account_is_chosen() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, edit(0, &app.rules_page())).await;
    act(&app, RulesIntent::Cancel).await;
    assert!(app.rules_page().focus_after_editor.is_some());

    let choose = |account: &str| RulesIntent::SelectAccount {
        account: account.to_owned(),
    };
    act(&app, choose("plain")).await;
    assert_eq!(app.rules_page().focus_after_editor, None);
    act(&app, choose("sieve")).await;
    assert_eq!(app.rules_page().focus_after_editor, None);
}

#[tokio::test]
async fn the_picker_names_an_account_from_the_start_and_keeps_the_one_chosen() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    let shown = || app.rules_page().selected;
    assert_eq!(shown().as_deref(), Some("plain"), "before the page opens");
    assert!(app.rules_intent(RulesIntent::Opened));
    assert_eq!(
        shown().as_deref(),
        Some("plain"),
        "while the accounts are asked"
    );
    app.run_rules().await;
    assert_eq!(
        shown().as_deref(),
        Some("sieve"),
        "the first that offers rules"
    );

    // Chosen while the accounts are asked again, the choice stands.
    app.rules_intent(RulesIntent::Opened);
    app.rules_intent(RulesIntent::SelectAccount {
        account: "plain".to_owned(),
    });
    app.run_rules().await;
    assert_eq!(shown().as_deref(), Some("plain"));
}
