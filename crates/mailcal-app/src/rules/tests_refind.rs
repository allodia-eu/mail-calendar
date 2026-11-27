//! A save that meets rules changed elsewhere: the edited rule found again by what it says, by
//! what it does whatever it is called and whether it runs, or by its name; a rule already holding
//! what is being saved taken as saved; and only a rule gone from every view of it saved as new.

use engine_core::rules::RuleName;
use engine_provider::ProviderError;
use mailcal_viewmodel::rules::{RuleElsewhere, RulesFailure, RulesResult};

use super::{
    super::model::same_rule,
    RulesIntent, act,
    editor::{change, set_value},
    fixture, id, rule,
};
use crate::tests_fakes::{FakeRules, sieve_vocabulary};

/// An app showing `news` and `bank`, the editor open on `bank` with its value edited.
async fn editing_bank() -> (
    crate::App<crate::tests_fakes::FakeProvider>,
    std::sync::Arc<FakeRules>,
) {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    act(&app, set_value(0, "bank statement")).await;
    (app, rules)
}

fn elsewhere(app: &crate::App<crate::tests_fakes::FakeProvider>) -> RulesResult {
    app.rule_editor()
        .expect("the editor stays open")
        .outcome
        .expect("an outcome on the editor")
        .result
}

fn names(rules: &[engine_core::rules::MailRule]) -> Vec<&str> {
    rules
        .iter()
        .map(|rule| rule.name.as_ref().map_or("", RuleName::as_str))
        .collect()
}

#[tokio::test]
async fn other_rules_changed_elsewhere_keep_the_draft_and_its_rule() {
    let (app, rules) = editing_bank().await;
    rules.changed_elsewhere(vec![rule("new"), rule("news"), rule("bank")]);

    act(&app, RulesIntent::Save).await;

    assert_eq!(rules.held().writes.len(), 0, "nothing written");
    let untouched = RuleElsewhere::Untouched;
    assert_eq!(
        elsewhere(&app),
        RulesResult::ChangedElsewhere { edited: untouched }
    );
    let editor = app.rule_editor().unwrap();
    assert!(!editor.is_new);
    assert_eq!(editor.conditions[0].values[0].text, "bank statement");
    assert_eq!(app.rules_page().rules.len(), 3, "read again");

    act(&app, RulesIntent::Save).await;
    let written = rules.held().writes[0].clone();
    assert_eq!(names(&written), ["new", "news", "bank"]);
    assert!(
        !same_rule(&written[2], &rule("bank")),
        "the edit, in the rule's place"
    );
}

#[tokio::test]
async fn a_rule_switched_off_or_renamed_elsewhere_is_found_and_replaced_not_duplicated() {
    for changed in [
        rule("bank").disabled(),
        rule("bank").named(RuleName::new("Bank").unwrap()),
    ] {
        let (app, rules) = editing_bank().await;
        rules.changed_elsewhere(vec![rule("news"), changed]);

        act(&app, RulesIntent::Save).await;

        let edited = RuleElsewhere::Changed;
        assert_eq!(elsewhere(&app), RulesResult::ChangedElsewhere { edited });
        assert!(!app.rule_editor().unwrap().is_new);
        act(&app, RulesIntent::Save).await;
        let written = rules.held().writes[0].clone();
        assert_eq!(written.len(), 2, "replaced, not added beside it");
        assert!(!same_rule(&written[1], &rule("bank")));
    }
}

#[tokio::test]
async fn a_rule_changed_elsewhere_that_kept_its_name_is_found_by_it() {
    let (app, rules) = editing_bank().await;
    let mut changed = rule("bank");
    changed.body = rule("savings").body;
    rules.changed_elsewhere(vec![rule("news"), changed]);

    act(&app, RulesIntent::Save).await;

    let edited = RuleElsewhere::Changed;
    assert_eq!(elsewhere(&app), RulesResult::ChangedElsewhere { edited });
    act(&app, RulesIntent::Save).await;
    assert_eq!(names(&rules.held().writes[0]), ["news", "bank"]);
}

#[tokio::test]
async fn a_rule_removed_elsewhere_is_said_so_and_saved_as_new() {
    let (app, rules) = editing_bank().await;
    rules.changed_elsewhere(vec![rule("news")]);

    act(&app, RulesIntent::Save).await;

    let edited = RuleElsewhere::Removed;
    assert_eq!(elsewhere(&app), RulesResult::ChangedElsewhere { edited });
    assert!(app.rule_editor().unwrap().is_new);
    act(&app, RulesIntent::Save).await;
    assert_eq!(names(&rules.held().writes[0]), ["news", "bank"]);
}

#[tokio::test]
async fn a_write_that_landed_but_was_answered_as_a_failure_is_not_saved_twice() {
    let (app, rules) = editing_bank().await;
    {
        let mut held = rules.held();
        held.write_failures
            .push_back(ProviderError::retryable("the answer was lost"));
        held.stored_anyway = true;
    }

    act(&app, RulesIntent::Save).await;
    let refused = RulesResult::Refused {
        failure: RulesFailure::Unreachable,
    };
    assert_eq!(elsewhere(&app), refused);
    act(&app, RulesIntent::Save).await;

    assert_eq!(app.rule_editor(), None, "taken as saved");
    assert_eq!(
        app.rules_page().outcome.unwrap().result,
        RulesResult::Saved {
            not_kept: Vec::new()
        }
    );
    let held = rules.held();
    assert_eq!(held.writes.len(), 1, "written once");
    assert_eq!(names(&held.rules), ["news", "bank"]);
}

#[tokio::test]
async fn a_new_rule_whose_write_landed_is_not_added_again() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules
        .held()
        .write_failures
        .push_back(ProviderError::retryable("the answer was lost"));
    rules.held().stored_anyway = true;
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(&app, set_value(0, "invoice")).await;
    act(
        &app,
        change(super::super::RuleEditorChange::SetActionKind {
            row: 0,
            kind: mailcal_viewmodel::rules::RuleActionKind::MarkRead,
        }),
    )
    .await;

    act(&app, RulesIntent::Save).await;
    act(&app, RulesIntent::Save).await;

    assert_eq!(app.rule_editor(), None);
    assert_eq!(rules.held().rules.len(), 2, "one new rule, not two");
}

#[tokio::test]
async fn a_read_that_fails_after_a_conflict_keeps_the_editor_whole_and_save_tries_again() {
    let (app, rules) = editing_bank().await;
    rules.changed_elsewhere(vec![rule("new"), rule("news"), rule("bank")]);
    rules
        .held()
        .read_failures
        .push_back(ProviderError::retryable("down"));

    act(&app, RulesIntent::Save).await;

    let editor = app.rule_editor().expect("still open");
    assert_eq!(editor.read_failure, Some(RulesFailure::Unreachable));
    assert_eq!(
        editor.name.as_deref(),
        Some("bank"),
        "its fields are still there"
    );
    assert!(editor.can_save, "Save tries again");
    act(&app, RulesIntent::Save).await;
    act(&app, RulesIntent::Save).await;
    assert_eq!(app.rule_editor(), None);
    assert_eq!(names(&rules.held().rules), ["new", "news", "bank"]);
}

#[tokio::test]
async fn the_editor_s_outcome_goes_when_the_next_save_starts() {
    let (app, rules) = editing_bank().await;
    rules
        .held()
        .write_failures
        .push_back(ProviderError::retryable("down"));
    act(&app, RulesIntent::Save).await;
    assert!(app.rule_editor().unwrap().outcome.is_some());

    assert!(app.rules_intent(RulesIntent::Save));

    assert_eq!(app.rule_editor().unwrap().outcome, None);
    assert_eq!(app.rules_page().outcome, None);
    app.run_rules().await;
}
