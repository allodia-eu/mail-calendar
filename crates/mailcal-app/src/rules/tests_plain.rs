//! The editor as a person meets it: a sentence of the rule as it stands, the mode asked only where
//! it matters, the expert kinds marked, a save that deletes mail asked about first, and Gmail's
//! word matching opened, edited and written back as the same rule.

use std::collections::BTreeSet;

use engine_api::{
    Action, AddressField, AddressPart, Condition, HeaderField, Keyword, MailRule, Match, PlanMode,
    RuleBody, SystemKeyword, TextOp, TextTest, plan_rules,
};
use mailcal_rules::mail_rules::{
    RuleActionKind, RuleConditionKind, RuleSaveQuestion, RuleTextOperator,
};

use super::{
    super::{RuleConditionList, RuleEditorChange},
    RulesIntent, act,
    editor::{change, set_value},
    fixture, id, rule,
};
use crate::tests_fakes::{FakeRules, gmail_vocabulary, sieve_vocabulary};

fn kind(row: usize, kind: RuleActionKind) -> RulesIntent {
    change(RuleEditorChange::SetActionKind { row, kind })
}

#[tokio::test]
async fn the_preview_says_what_is_filled_in_and_leaves_the_rest_out() {
    let rules = FakeRules::new(Vec::new(), sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    let editor = app.rule_editor().unwrap();
    assert!(editor.preview.conditions.is_empty(), "the value is empty");
    assert_eq!(editor.preview.actions.len(), 1);

    act(&app, set_value(0, "invoice")).await;
    act(&app, change(RuleEditorChange::AddAction)).await;
    act(&app, kind(1, RuleActionKind::Forward)).await;
    let preview = app.rule_editor().unwrap().preview;
    assert_eq!(preview.conditions[0].values, ["invoice"]);
    assert_eq!(
        preview.conditions[0].operator,
        Some(RuleTextOperator::Contains)
    );
    assert_eq!(
        preview.actions.len(),
        1,
        "a forward without its address is left out"
    );
}

#[tokio::test]
async fn the_mode_is_asked_only_of_two_conditions_or_more() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    assert_eq!(app.rule_editor().unwrap().match_any, None);
    act(
        &app,
        change(RuleEditorChange::AddCondition {
            list: RuleConditionList::Conditions,
        }),
    )
    .await;
    assert_eq!(app.rule_editor().unwrap().match_any, Some(false));
}

#[tokio::test]
async fn a_new_rule_has_no_switch_and_the_expert_kinds_are_marked() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    let editor = app.rule_editor().unwrap();
    assert_eq!(editor.enabled, None, "a new rule starts on");
    assert_eq!(editor.expert_condition_kinds, [RuleConditionKind::Header]);
    assert_eq!(editor.expert_action_kinds, [RuleActionKind::Redirect]);
    assert!(editor.stop_expert);
    act(&app, RulesIntent::Cancel).await;

    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    assert_eq!(app.rule_editor().unwrap().enabled, Some(true));
}

#[tokio::test]
async fn a_save_that_adds_a_delete_for_good_asks_first_and_is_refused_unasked() {
    let rules = FakeRules::new(Vec::new(), sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(&app, set_value(0, "spam")).await;
    act(&app, kind(0, RuleActionKind::Delete)).await;
    let editor = app.rule_editor().unwrap();
    assert!(editor.actions[0].destructive && editor.can_save);
    assert_eq!(editor.save_asks, Some(RuleSaveQuestion::DeletesMail));

    assert!(
        !app.rules_intent(RulesIntent::Save),
        "refused until the person answered"
    );
    assert_eq!(rules.held().writes.len(), 0);
    act(&app, RulesIntent::SaveConfirmed).await;
    assert_eq!(rules.held().writes.len(), 1);

    // A delete read from the server and left as it was asks nothing.
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    let editor = app.rule_editor().unwrap();
    assert!(editor.actions[0].destructive);
    assert_eq!(editor.save_asks, None);
}

/// A Gmail filter as the engine reads one: the sender by words with its display name, and the
/// subject by words.
fn gmail_rule(sender: &str) -> MailRule {
    let words = |value: &str| TextTest::new(TextOp::Words, vec![value.to_owned()]).unwrap();
    MailRule::typed(
        Match::all(vec![
            Condition::Address {
                field: AddressField::From,
                part: AddressPart::WithName,
                test: words(sender),
            },
            Condition::Header {
                field: HeaderField::Subject,
                test: words("invoice"),
            },
        ]),
        vec![Action::AddKeywords(BTreeSet::from([Keyword::system(
            SystemKeyword::Seen,
        )]))],
    )
}

#[tokio::test]
async fn a_gmail_rule_matching_by_words_opens_edits_and_is_written_as_the_same_rule() {
    let rules = FakeRules::new(vec![gmail_rule("bob")], gmail_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    let page = app.rules_page();
    let summary = page.rules[0].summary.as_ref().unwrap();
    assert_eq!(
        summary.conditions[0].operator,
        Some(RuleTextOperator::Words)
    );
    assert!(page.rules[0].can_edit && !page.rules[0].made_elsewhere);

    act(&app, RulesIntent::Edit { rule: id(&page, 0) }).await;
    let editor = app.rule_editor().expect("opens in the editor");
    assert_eq!(editor.conditions[0].operators, [RuleTextOperator::Words]);
    assert!(editor.condition_kinds.contains(&RuleConditionKind::Subject));
    assert!(!editor.condition_kinds.contains(&RuleConditionKind::To));
    act(&app, set_value(0, "alice")).await;
    act(&app, RulesIntent::Save).await;

    assert_eq!(app.rule_editor(), None, "saved");
    let written = rules.held().rules[0].clone();
    let RuleBody::Typed(typed) = &written.body else {
        panic!("typed");
    };
    let expected = gmail_rule("alice");
    let RuleBody::Typed(wanted) = &expected.body else {
        unreachable!();
    };
    assert_eq!(
        typed.when, wanted.when,
        "the sender by words, with its name"
    );
    let plan = plan_rules(&[expected], &gmail_vocabulary(), PlanMode::Edit);
    assert_eq!(plan.outcomes[0].kept, engine_api::Kept::Whole);
}

#[tokio::test]
async fn a_new_gmail_rule_offers_the_sender_by_words() {
    let rules = FakeRules::new(Vec::new(), gmail_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(
        &app,
        change(RuleEditorChange::SetConditionKind {
            list: RuleConditionList::Conditions,
            row: 0,
            kind: RuleConditionKind::From,
        }),
    )
    .await;
    let editor = app.rule_editor().unwrap();
    assert_eq!(editor.conditions[0].operator, Some(RuleTextOperator::Words));
}
