//! A rule's switch drawn in the position being written, and an outcome that confirms going while
//! one to read stays until the next is known.

use engine_api::ProviderError;
use engine_provider::TargetRefusal;
use mailcal_rules::mail_rules::{RulesFailure, RulesResult};

use super::{RulesIntent, fixture, id, rule};
use crate::tests_fakes::{FakeRules, sieve_vocabulary};

fn toggle(app: &crate::App<crate::tests_fakes::FakeProvider>) -> RulesIntent {
    RulesIntent::Toggle {
        rule: id(&app.rules_page(), 0),
    }
}

#[tokio::test]
async fn the_switch_shows_the_position_being_written_and_a_confirmation_is_transient() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    assert!(app.rules_intent(RulesIntent::Opened));
    app.run_rules().await;
    assert!(app.rules_page().rules[0].enabled);

    assert!(app.rules_intent(toggle(&app)));
    assert!(
        !app.rules_page().rules[0].enabled,
        "the position being written"
    );
    app.run_rules().await;

    let page = app.rules_page();
    assert!(!page.rules[0].enabled);
    let outcome = page.outcome.unwrap();
    assert!(matches!(outcome.result, RulesResult::Saved { .. }));
    assert!(outcome.transient, "nothing to read: a toast");
}

#[tokio::test]
async fn a_switch_whose_write_fails_is_the_servers_again_and_the_outcome_stays() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules
        .held()
        .write_failures
        .push_back(ProviderError::refused_by_target(TargetRefusal::StorageFull));
    let (app, _) = fixture(&rules);
    assert!(app.rules_intent(RulesIntent::Opened));
    app.run_rules().await;

    assert!(app.rules_intent(toggle(&app)));
    assert!(!app.rules_page().rules[0].enabled);
    app.run_rules().await;
    let page = app.rules_page();
    assert!(page.rules[0].enabled, "the server's position");
    let refused = page.outcome.unwrap();
    assert_eq!(
        refused.result,
        RulesResult::Refused {
            failure: RulesFailure::StorageFull
        }
    );
    assert!(!refused.transient, "said on the page");

    // The next change keeps the line in its place until its own outcome is known.
    assert!(app.rules_intent(toggle(&app)));
    assert_eq!(app.rules_page().outcome, Some(refused.clone()));
    app.run_rules().await;
    let next = app.rules_page().outcome.unwrap();
    assert!(next.serial > refused.serial && next.transient);
}
