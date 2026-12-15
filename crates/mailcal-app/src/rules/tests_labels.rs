//! The rule action that applies labels, over a fake account's rules and labels: what the editor
//! offers and refuses, how one or several labels are shown, edited and written, and what a Gmail
//! filter that adds a label comes to.

use std::{collections::BTreeSet, sync::Arc};

use engine_api::{
    AccountId, Action, Label, LabelAxis, LabelId, MailRule, MailboxRole, Match, PlanMode, RuleBody,
    RuleLimit, RuleMailbox, plan_rules,
};
use mailcal_viewmodel::rules::{RuleActionKind, RuleLossReason, RulePartView};

use super::{
    super::{RuleEditorChange, model::same_rule, offer::problems},
    RulesIntent, act,
    editor::{change, set_value},
    id,
};
use crate::{
    App,
    tests_fakes::{
        FakeLabels, FakeProvider, FakeRules, account, app, gmail_vocabulary, label_id,
        sieve_vocabulary,
    },
};

fn labels_of(axis: LabelAxis, names: &[&str]) -> Vec<Label> {
    names
        .iter()
        .map(|name| Label::new(label_id(axis, name), *name))
        .collect()
}

/// One account `mail` holding `rules` and `labels`, its labels synced and the page opened.
async fn opened(rules: &Arc<FakeRules>, labels: Arc<FakeLabels>) -> App<FakeProvider> {
    let surfaces = Arc::default();
    let app = app(
        vec![account(
            "mail",
            FakeProvider::new()
                .with_rules(Arc::clone(rules))
                .with_labels(labels),
        )],
        &surfaces,
    );
    app.refresh_account(&AccountId::try_from("mail").unwrap())
        .await;
    act(&app, RulesIntent::Opened).await;
    app
}

fn categories() -> Arc<FakeLabels> {
    FakeLabels::categories(
        Vec::new(),
        labels_of(LabelAxis::Category, &["work", "Banking"]),
    )
}

fn category_vocabulary() -> engine_api::RuleVocabulary {
    sieve_vocabulary().with_label_axis(LabelAxis::Category)
}

fn applying(ids: &[LabelId]) -> MailRule {
    MailRule::typed(
        Match::all(Vec::new()),
        vec![Action::AddLabels(ids.iter().cloned().collect())],
    )
}

fn category(text: &str) -> LabelId {
    label_id(LabelAxis::Category, text)
}

#[tokio::test]
async fn apply_label_is_offered_where_the_rules_apply_labels_and_the_account_lists_one() {
    let rules = FakeRules::new(Vec::new(), category_vocabulary());
    let app = opened(&rules, categories()).await;
    act(&app, RulesIntent::New).await;
    let editor = app.rule_editor().unwrap();
    assert!(editor.action_kinds.contains(&RuleActionKind::ApplyLabel));
    assert!(
        !editor
            .expert_action_kinds
            .contains(&RuleActionKind::ApplyLabel)
    );
    let names: Vec<_> = editor
        .labels
        .iter()
        .map(|look| look.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["Banking", "work"],
        "by name, as the labels page lists them"
    );

    // Rules that keep no label axis offer none, whatever the account lists.
    let rules = FakeRules::new(Vec::new(), sieve_vocabulary());
    let app = opened(&rules, categories()).await;
    act(&app, RulesIntent::New).await;
    let editor = app.rule_editor().unwrap();
    assert!(!editor.action_kinds.contains(&RuleActionKind::ApplyLabel));
    assert_eq!(editor.labels, []);

    // An account listing no label has nothing to apply.
    let rules = FakeRules::new(Vec::new(), category_vocabulary());
    let app = opened(&rules, FakeLabels::categories(Vec::new(), Vec::new())).await;
    act(&app, RulesIntent::New).await;
    assert!(
        !app.rule_editor()
            .unwrap()
            .action_kinds
            .contains(&RuleActionKind::ApplyLabel)
    );
}

#[tokio::test]
async fn a_rule_applying_a_label_is_built_in_the_editor_and_written_as_one_action() {
    let rules = FakeRules::new(Vec::new(), category_vocabulary());
    let app = opened(&rules, categories()).await;
    act(&app, RulesIntent::New).await;
    act(&app, set_value(0, "invoice")).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::ApplyLabel,
        }),
    )
    .await;
    let row = &app.rule_editor().unwrap().actions[0];
    assert!(row.takes_labels && row.needs_label && !row.labels[0].chosen);
    assert!(
        !app.rule_editor().unwrap().can_save,
        "a label is chosen first"
    );

    // An id the list does not hold changes nothing.
    let set = |label: &str| {
        change(RuleEditorChange::SetLabel {
            row: 0,
            label: 0,
            id: label.to_owned(),
        })
    };
    act(&app, set("category:nope")).await;
    assert!(app.rule_editor().unwrap().actions[0].needs_label);
    act(&app, set("category:work")).await;
    let editor = app.rule_editor().unwrap();
    let row = &editor.actions[0];
    assert!(!row.needs_label && row.labels[0].chosen && row.labels[0].known);
    assert_eq!(row.labels[0].look.name, "work");
    assert_eq!(editor.preview.actions[0].labels[0].look.name, "work");
    assert!(editor.can_save);

    act(&app, RulesIntent::Save).await;
    assert_eq!(app.rule_editor(), None);
    let written = &rules.held().writes[0][0];
    let RuleBody::Typed(typed) = &written.body else {
        panic!("typed");
    };
    assert_eq!(
        typed.actions,
        [Action::AddLabels(BTreeSet::from([category("work")]))]
    );
}

#[tokio::test]
async fn a_rule_with_several_labels_has_a_picker_for_each_and_names_one_not_listed_by_its_id() {
    let read = applying(&[category("Banking"), category("gone")]);
    let rules = FakeRules::new(vec![read.clone()], category_vocabulary());
    let app = opened(&rules, categories()).await;
    let page = app.rules_page();
    let summary = page.rules[0].summary.as_ref().unwrap();
    assert_eq!(summary.actions[0].kind, Some(RuleActionKind::ApplyLabel));
    let shown: Vec<_> = summary.actions[0]
        .labels
        .iter()
        .map(|label| (label.look.name.as_str(), label.known))
        .collect();
    assert_eq!(shown, [("Banking", true), ("gone", false)]);
    assert!(page.rules[0].can_edit && !page.rules[0].made_elsewhere);

    act(&app, RulesIntent::Edit { rule: id(&page, 0) }).await;
    let editor = app.rule_editor().unwrap();
    let row = &editor.actions[0];
    assert_eq!(row.labels.len(), 2);
    assert!(
        row.can_remove_label && !row.can_add_label,
        "both listed labels are not both held"
    );
    assert!(
        !row.needs_label,
        "a row read and not changed is never refused"
    );
    // Saved unchanged, it is written back as it was read.
    act(&app, RulesIntent::Save).await;
    assert!(same_rule(&rules.held().writes[0][0], &read));

    // Taking one off and putting another on is an edit like any.
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    act(
        &app,
        change(RuleEditorChange::RemoveLabel { row: 0, label: 1 }),
    )
    .await;
    let row = &app.rule_editor().unwrap().actions[0];
    assert_eq!(row.labels.len(), 1);
    assert!(!row.can_remove_label && row.can_add_label);
    act(&app, change(RuleEditorChange::AddLabel { row: 0 })).await;
    assert!(app.rule_editor().unwrap().actions[0].needs_label);
    act(
        &app,
        change(RuleEditorChange::SetLabel {
            row: 0,
            label: 1,
            id: "category:work".to_owned(),
        }),
    )
    .await;
    act(&app, RulesIntent::Save).await;
    let written = &rules.held().writes[1][0];
    let RuleBody::Typed(typed) = &written.body else {
        panic!("typed");
    };
    assert_eq!(
        typed.actions,
        [Action::AddLabels(BTreeSet::from([
            category("Banking"),
            category("work")
        ]))]
    );
}

fn gmail_vocabulary_with_labels() -> engine_api::RuleVocabulary {
    gmail_vocabulary()
        .with_limit(RuleLimit::NoArchiveWithLabel)
        .with_label_axis(LabelAxis::Mailbox)
}

#[tokio::test]
async fn a_gmail_filter_that_adds_a_label_is_an_editable_rule_and_round_trips() {
    let label = label_id(LabelAxis::Mailbox, "Label_1");
    let filter = MailRule::typed(
        Match::all(vec![engine_api::Condition::Address {
            field: engine_api::AddressField::From,
            part: engine_api::AddressPart::WithName,
            test: engine_api::TextTest::new(engine_api::TextOp::Words, vec!["bob".to_owned()])
                .unwrap(),
        }]),
        vec![Action::AddLabels(BTreeSet::from([label.clone()]))],
    );
    let rules = FakeRules::new(vec![filter.clone()], gmail_vocabulary_with_labels());
    let gmail = FakeLabels::mailboxes(Vec::new(), vec![Label::new(label.clone(), "Receipts")]);
    let app = opened(&rules, gmail).await;

    let page = app.rules_page();
    assert!(page.rules[0].can_edit && !page.rules[0].made_elsewhere);
    let summary = page.rules[0].summary.as_ref().unwrap();
    assert_eq!(summary.actions[0].labels[0].look.name, "Receipts");

    act(&app, RulesIntent::Edit { rule: id(&page, 0) }).await;
    let editor = app.rule_editor().unwrap();
    assert!(editor.action_kinds.contains(&RuleActionKind::ApplyLabel));
    assert!(editor.problems.is_empty() && editor.can_save);
    assert!(
        !editor.actions[0].can_add_label,
        "Gmail keeps a label as a folder: one per rule"
    );
    act(&app, RulesIntent::Save).await;
    assert!(same_rule(&rules.held().writes[0][0], &filter));
    assert!(
        same_rule(&rules.held().rules[0], &filter),
        "stored as it was read"
    );
}

#[test]
fn a_label_beside_an_archive_is_worded_as_the_limit_that_refuses_it() {
    let label = label_id(LabelAxis::Mailbox, "Label_1");
    let pair = MailRule::typed(
        Match::default(),
        vec![
            Action::FileInto {
                mailbox: RuleMailbox::Role(MailboxRole::Archive),
                copy: false,
            },
            Action::AddLabels(BTreeSet::from([label])),
        ],
    );
    let vocabulary = gmail_vocabulary_with_labels();
    let (losses, whole) = problems(&pair, &vocabulary);
    assert!(!whole);
    let reasons: Vec<_> = losses
        .iter()
        .filter(|loss| matches!(loss.part, RulePartView::Action(_)))
        .map(|loss| loss.reason)
        .collect();
    assert_eq!(reasons, [RuleLossReason::LabelBesideArchive]);
    // The engine's own plan is what refuses it.
    let plan = plan_rules(&[pair], &vocabulary, PlanMode::Edit);
    assert!(
        plan.outcomes[0]
            .losses
            .iter()
            .any(|loss| loss.part == engine_api::RulePart::Action(1))
    );
}

#[test]
fn rules_applying_different_labels_have_different_keys() {
    let keys = super::super::keys::keys(&[
        applying(&[category("work")]),
        applying(&[category("Banking")]),
    ]);
    assert_ne!(keys[0], keys[1]);
}
