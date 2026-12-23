//! A size condition in KB or MB: the unit is the core's, which converts to bytes for the engine
//! and shows a size read from the server in the largest unit that holds it whole.

use engine_api::{Condition, SizeBound};
use mailcal_rules::mail_rules::{RuleConditionKind, RuleSizeUnit, RuleValueRefusal};

use super::{
    super::{RuleConditionList, RuleEditorChange},
    RulesIntent, act,
    editor::{change, set_value},
    fixture, id, rule,
};
use crate::tests_fakes::{FakeRules, sieve_vocabulary};

const MB: u64 = 1024 * 1024;

fn larger_than(bytes: u64) -> engine_api::MailRule {
    engine_api::MailRule::typed(
        engine_api::Match::all(vec![Condition::Size(SizeBound::Over(bytes))]),
        vec![engine_api::Action::Discard],
    )
}

fn unit(unit: RuleSizeUnit) -> RulesIntent {
    change(RuleEditorChange::SetSizeUnit {
        list: RuleConditionList::Conditions,
        row: 0,
        unit,
    })
}

#[tokio::test]
async fn a_size_read_from_the_server_is_shown_in_the_largest_whole_unit() {
    let rules = FakeRules::new(
        vec![larger_than(5 * MB), larger_than(1_500 * 1024)],
        sieve_vocabulary(),
    );
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    let page = app.rules_page();
    let size = |at: usize| {
        let condition = &page.rules[at].summary.as_ref().unwrap().conditions[0];
        (
            condition.size_amount,
            condition.size_unit,
            condition.values.clone(),
        )
    };
    assert_eq!(
        size(0),
        (Some(5), Some(RuleSizeUnit::Mb), vec!["5".to_owned()])
    );
    assert_eq!(
        size(1),
        (Some(1_500), Some(RuleSizeUnit::Kb), vec!["1500".to_owned()])
    );
    act(&app, RulesIntent::Edit { rule: id(&page, 0) }).await;
    let row = &app.rule_editor().unwrap().conditions[0];
    assert_eq!(
        (row.size_amount, row.size_unit),
        (Some(5), Some(RuleSizeUnit::Mb))
    );
}

#[tokio::test]
async fn a_size_in_mb_is_written_as_bytes_and_reads_back_as_mb() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(
        &app,
        change(RuleEditorChange::SetConditionKind {
            list: RuleConditionList::Conditions,
            row: 0,
            kind: RuleConditionKind::LargerThan,
        }),
    )
    .await;
    assert_eq!(
        app.rule_editor().unwrap().conditions[0].size_unit,
        Some(RuleSizeUnit::Kb),
        "a new size starts in KB"
    );
    act(&app, set_value(0, "5")).await;
    act(&app, unit(RuleSizeUnit::Mb)).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: mailcal_rules::mail_rules::RuleActionKind::MarkRead,
        }),
    )
    .await;
    act(&app, RulesIntent::Save).await;

    let written = rules.held().writes[0].last().unwrap().clone();
    let engine_api::RuleBody::Typed(typed) = &written.body else {
        panic!("a typed rule");
    };
    assert_eq!(
        typed.when.conditions,
        [Condition::Size(SizeBound::Over(5_242_880))]
    );
    let page = app.rules_page();
    let condition = &page.rules[1].summary.as_ref().unwrap().conditions[0];
    assert_eq!(
        (condition.size_amount, condition.size_unit),
        (Some(5), Some(RuleSizeUnit::Mb))
    );
}

#[tokio::test]
async fn a_number_too_large_for_its_unit_is_refused() {
    let rules = FakeRules::new(Vec::new(), sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(
        &app,
        change(RuleEditorChange::SetConditionKind {
            list: RuleConditionList::Conditions,
            row: 0,
            kind: RuleConditionKind::SmallerThan,
        }),
    )
    .await;
    let huge = (u64::MAX / 1024).to_string();
    act(&app, set_value(0, &huge)).await;
    act(&app, unit(RuleSizeUnit::Kb)).await;
    assert_eq!(
        app.rule_editor().unwrap().conditions[0].values[0].refusal,
        None
    );
    act(&app, unit(RuleSizeUnit::Mb)).await;
    let editor = app.rule_editor().unwrap();
    assert_eq!(
        editor.conditions[0].values[0].refusal,
        Some(RuleValueRefusal::NotANumber),
        "the same number no longer fits in bytes"
    );
    assert!(!editor.can_save);
}
