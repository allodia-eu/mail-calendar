//! The rule editor over a fake account's rules: what it offers, what it refuses, and what a save
//! writes and comes to, the rules changed elsewhere and an answer lost included.

use engine_core::rules::{RuleFeature, RuleLimit, TextOp};
use engine_provider::{ProviderError, TargetRefusal};
use mailcal_viewmodel::rules::{
    RuleActionKind, RuleConditionKind, RuleLossReason, RulePartView, RuleTextOperator,
    RuleValueRefusal, RulesChangeKind, RulesFailure, RulesResult,
};

use super::{
    super::{RuleConditionList, RuleEditorChange},
    RulesIntent, act, fixture, id, rule,
};
use crate::tests_fakes::{FakeRules, sieve_vocabulary};

fn change(change: RuleEditorChange) -> RulesIntent {
    RulesIntent::Change(change)
}

fn set_value(row: usize, text: &str) -> RulesIntent {
    change(RuleEditorChange::SetValue {
        list: RuleConditionList::Conditions,
        row,
        value: 0,
        text: text.to_owned(),
    })
}

#[tokio::test]
async fn a_new_rule_starts_with_one_condition_and_one_action_and_is_added_last() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    act(&app, RulesIntent::New).await;
    let editor = app.rule_editor().expect("open");
    assert!(editor.is_new && app.rules_page().editor_open);
    assert_eq!(editor.conditions.len(), 1);
    assert_eq!(editor.actions.len(), 1);
    assert_eq!(
        editor.conditions[0].values[0].refusal,
        Some(RuleValueRefusal::Empty)
    );
    assert!(!editor.can_save);

    act(&app, set_value(0, "invoice")).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::MarkRead,
        }),
    )
    .await;
    act(
        &app,
        change(RuleEditorChange::SetName {
            name: " Invoices ".to_owned(),
        }),
    )
    .await;
    assert!(app.rule_editor().unwrap().can_save);
    act(&app, RulesIntent::Save).await;

    assert_eq!(
        app.rule_editor(),
        None,
        "a save the account kept closes the editor"
    );
    let written = &rules.held().writes[0];
    assert_eq!(written.len(), 2);
    assert_eq!(written[0], rule("news"), "the others as read");
    assert_eq!(written[1].name.as_ref().unwrap().as_str(), "Invoices");
    let page = app.rules_page();
    assert_eq!(page.rules.len(), 2);
    let outcome = page.outcome.unwrap();
    assert_eq!(outcome.change, RulesChangeKind::Save);
    assert_eq!(
        outcome.result,
        RulesResult::Saved {
            not_kept: Vec::new()
        }
    );
}

#[tokio::test]
async fn the_editor_offers_only_what_the_account_holds_exactly() {
    let vocabulary = sieve_vocabulary()
        .without(RuleFeature::Name)
        .without(RuleFeature::Stop)
        .without(RuleFeature::Except)
        .without(RuleFeature::Body(TextOp::Contains))
        .without(RuleFeature::AddressText(TextOp::Is));
    let rules = FakeRules::new(Vec::new(), vocabulary);
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;

    let editor = app.rule_editor().unwrap();
    assert_eq!(editor.name, None);
    assert_eq!(editor.stop, None);
    assert_eq!(editor.exceptions, None);
    assert_eq!(editor.enabled, Some(true));
    assert_eq!(editor.match_any, Some(false));
    assert!(!editor.condition_kinds.contains(&RuleConditionKind::Body));
    assert!(
        editor
            .condition_kinds
            .contains(&RuleConditionKind::LargerThan)
    );
    assert_eq!(editor.conditions[0].kind, RuleConditionKind::From);
    assert_eq!(editor.conditions[0].operators, [RuleTextOperator::Contains]);
    assert!(editor.action_kinds.contains(&RuleActionKind::MoveToTrash));
    assert!(editor.action_kinds.contains(&RuleActionKind::Forward));
}

#[tokio::test]
async fn a_refused_field_holds_save_and_says_why() {
    let rules = FakeRules::new(Vec::new(), sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    let kind = |row, kind| {
        change(RuleEditorChange::SetConditionKind {
            list: RuleConditionList::Conditions,
            row,
            kind,
        })
    };

    act(&app, kind(0, RuleConditionKind::LargerThan)).await;
    act(&app, set_value(0, "a lot")).await;
    act(
        &app,
        change(RuleEditorChange::AddCondition {
            list: RuleConditionList::Conditions,
        }),
    )
    .await;
    act(&app, kind(1, RuleConditionKind::Header)).await;
    act(
        &app,
        change(RuleEditorChange::SetHeader {
            list: RuleConditionList::Conditions,
            row: 1,
            name: "X Spam".to_owned(),
        }),
    )
    .await;
    act(&app, set_value(1, "two\nlines")).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::Forward,
        }),
    )
    .await;
    act(
        &app,
        change(RuleEditorChange::SetAddress {
            row: 0,
            address: 0,
            text: "bob".to_owned(),
        }),
    )
    .await;

    let editor = app.rule_editor().unwrap();
    assert_eq!(
        editor.conditions[0].values[0].refusal,
        Some(RuleValueRefusal::NotANumber)
    );
    assert!(!editor.conditions[0].can_add_value, "a size has one value");
    let header = &editor.conditions[1];
    assert_eq!(
        header.header.as_ref().unwrap().refusal,
        Some(RuleValueRefusal::NotAHeaderName)
    );
    assert_eq!(header.values[0].refusal, Some(RuleValueRefusal::LineBreak));
    assert_eq!(
        editor.actions[0].addresses[0].refusal,
        Some(RuleValueRefusal::NotAnAddress)
    );
    assert!(!editor.can_save);
    act(&app, RulesIntent::Save).await;
    assert_eq!(rules.held().writes.len(), 0, "Save is held");

    act(&app, change(RuleEditorChange::RemoveAction { row: 0 })).await;
    assert!(app.rule_editor().unwrap().no_action);
}

#[tokio::test]
async fn a_rule_the_account_would_not_keep_whole_holds_save_and_says_which_part() {
    let vocabulary = sieve_vocabulary().with_limit(RuleLimit::OneTestPerKind);
    let rules = FakeRules::new(Vec::new(), vocabulary);
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(&app, set_value(0, "a@example.org")).await;
    act(
        &app,
        change(RuleEditorChange::AddCondition {
            list: RuleConditionList::Conditions,
        }),
    )
    .await;
    act(&app, set_value(1, "b@example.org")).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::MarkRead,
        }),
    )
    .await;

    let editor = app.rule_editor().unwrap();
    assert!(!editor.can_save);
    assert_eq!(editor.problems[0].part, RulePartView::Condition(1));
    assert_eq!(editor.problems[0].reason, RuleLossReason::NotExpressible);
}

#[tokio::test]
async fn an_edit_is_written_in_place_and_an_untouched_rule_exactly_as_read() {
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
    let editor = app.rule_editor().unwrap();
    assert!(!editor.is_new);
    assert_eq!(editor.name.as_deref(), Some("bank"));
    assert_eq!(editor.conditions[0].values[0].text, "bank");
    act(&app, RulesIntent::Save).await;
    assert_eq!(rules.held().writes[0][1], rule("bank"));

    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    act(&app, set_value(0, "bank statement")).await;
    act(&app, RulesIntent::Save).await;
    let written = &rules.held().writes[1];
    assert_eq!(written.len(), 2);
    assert_eq!(written[0], rule("news"));
    assert_ne!(written[1], rule("bank"));
    assert_eq!(
        app.rules_page().rules[1]
            .summary
            .as_ref()
            .unwrap()
            .conditions[0]
            .values,
        ["bank statement"]
    );
}

#[tokio::test]
async fn rules_changed_elsewhere_keep_the_editor_and_find_its_rule_again() {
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
    rules.changed_elsewhere(vec![rule("new"), rule("news"), rule("bank")]);

    act(&app, RulesIntent::Save).await;

    assert_eq!(rules.held().writes.len(), 0, "nothing written");
    let editor = app.rule_editor().expect("stays open");
    assert!(!editor.is_new);
    assert_eq!(
        editor.conditions[0].values[0].text, "bank statement",
        "the draft stays"
    );
    let changed = RulesResult::ChangedElsewhere { edited_gone: false };
    assert_eq!(editor.outcome.unwrap().result, changed);
    assert_eq!(app.rules_page().rules.len(), 3, "read again");

    act(&app, RulesIntent::Save).await;
    let written = &rules.held().writes[0];
    assert_eq!(written.len(), 3);
    assert_eq!(written[2].name.as_ref().unwrap().as_str(), "bank");
    assert_ne!(written[2], rule("bank"));
}

#[tokio::test]
async fn a_rule_gone_elsewhere_is_saved_as_new_and_the_outcome_says_so() {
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
    rules.changed_elsewhere(vec![rule("news")]);

    act(&app, RulesIntent::Save).await;

    let editor = app.rule_editor().unwrap();
    assert!(editor.is_new);
    assert_eq!(
        editor.outcome.unwrap().result,
        RulesResult::ChangedElsewhere { edited_gone: true }
    );
    act(&app, RulesIntent::Save).await;
    assert_eq!(rules.held().writes[0], [rule("news"), rule("bank")]);
}

#[tokio::test]
async fn a_write_whose_answer_was_lost_reads_again_and_says_it_may_have_been_saved() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    {
        let mut held = rules.held();
        held.write_failures
            .push_back(ProviderError::needs_confirmation("no answer"));
        held.stored_anyway = true;
    }
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    act(&app, set_value(0, "newsletter")).await;
    let reads = rules.held().reads;

    act(&app, RulesIntent::Save).await;

    assert_eq!(app.rule_editor(), None);
    assert_eq!(rules.held().reads, reads + 1);
    let page = app.rules_page();
    assert_eq!(page.outcome.unwrap().result, RulesResult::MayHaveSaved);
    let values = &page.rules[0].summary.as_ref().unwrap().conditions[0].values;
    assert_eq!(values, &["newsletter"], "what the server holds now");
}

#[tokio::test]
async fn a_refused_write_keeps_the_editor_open_and_says_why() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules
        .held()
        .write_failures
        .push_back(ProviderError::refused_by_target(TargetRefusal::StorageFull));
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;

    act(&app, RulesIntent::Save).await;

    let refused = RulesResult::Refused {
        failure: RulesFailure::StorageFull,
    };
    assert_eq!(app.rule_editor().unwrap().outcome.unwrap().result, refused);
    assert!(app.rule_editor().unwrap().can_save, "it can be tried again");
    act(&app, RulesIntent::Cancel).await;
    assert_eq!(app.rule_editor(), None);
}
