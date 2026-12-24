//! The label action's editing rules and what the engine's own Gmail and Graph vocabularies make of
//! it: what may be added and set, which labels are offered, and how a limit is worded.

use std::collections::BTreeSet;

use engine_api::{
    Action, Label, LabelAxis, MailRule, MailboxRole, Match, RuleBody, RuleMailbox, RulePart,
};
use mailcal_rules::mail_rules::{RuleActionKind, RuleLossReason, RulePartView};

use super::{
    super::{RuleEditorChange, offer::problems},
    RulesIntent, act,
    editor::{change, set_value},
    id,
    labels::{applying, categories, category, category_vocabulary, labels_of, opened},
};
use crate::tests_fakes::{FakeLabels, FakeRules, engine, label_id, sieve_vocabulary};

fn set_label(row: usize, label: usize, id: &str) -> RulesIntent {
    change(RuleEditorChange::SetLabel {
        row,
        label,
        id: id.to_owned(),
    })
}

async fn edit_first(app: &crate::App<crate::tests_fakes::FakeProvider>) {
    let page = app.rules_page();
    act(app, RulesIntent::Edit { rule: id(&page, 0) }).await;
}

#[tokio::test]
async fn a_label_may_be_added_while_one_offered_is_not_on_the_row_and_not_otherwise() {
    let rules = FakeRules::new(vec![applying(&[category("work")])], category_vocabulary());
    let app = opened(&rules, categories()).await;
    edit_first(&app).await;
    assert!(app.rule_editor().unwrap().actions[0].can_add_label);

    act(&app, change(RuleEditorChange::AddLabel { row: 0 })).await;
    assert_eq!(app.rule_editor().unwrap().actions[0].labels.len(), 2);
    act(&app, set_label(0, 1, "category:Banking")).await;
    // Both offered labels are on the row: nothing is left to add.
    let row = &app.rule_editor().unwrap().actions[0];
    assert!(!row.can_add_label);
    act(&app, change(RuleEditorChange::AddLabel { row: 0 })).await;
    assert_eq!(app.rule_editor().unwrap().actions[0].labels.len(), 2);
}

#[tokio::test]
async fn a_label_another_picker_of_the_row_holds_or_one_not_offered_is_not_set() {
    let rules = FakeRules::new(vec![applying(&[category("work")])], category_vocabulary());
    let app = opened(&rules, categories()).await;
    edit_first(&app).await;
    act(&app, change(RuleEditorChange::AddLabel { row: 0 })).await;

    act(&app, set_label(0, 1, "category:work")).await;
    assert!(!app.rule_editor().unwrap().actions[0].labels[1].chosen);
    act(&app, set_label(0, 1, "keyword:work")).await;
    assert!(!app.rule_editor().unwrap().actions[0].labels[1].chosen);
    act(&app, set_label(0, 1, "category:nope")).await;
    assert!(!app.rule_editor().unwrap().actions[0].labels[1].chosen);
    // The picker already holding an id may set it again.
    act(&app, set_label(0, 0, "category:work")).await;
    assert!(app.rule_editor().unwrap().actions[0].labels[0].chosen);
}

#[tokio::test]
async fn outlook_compares_a_category_name_ignoring_case() {
    let rules = FakeRules::new(vec![applying(&[category("Work")])], category_vocabulary());
    let only_work = FakeLabels::categories(Vec::new(), labels_of(LabelAxis::Category, &["work"]));
    let app = opened(&rules, only_work).await;
    edit_first(&app).await;
    let row = &app.rule_editor().unwrap().actions[0];
    assert!(
        row.labels[0].known,
        "the account's `work` is the rule's `Work`"
    );
    assert_eq!(row.labels[0].look.name, "work");
    assert!(
        !row.can_add_label,
        "the one label offered is already on the row"
    );
}

#[tokio::test]
async fn the_last_label_stays_and_a_gmail_rule_holds_one() {
    let rules = FakeRules::new(vec![applying(&[category("work")])], category_vocabulary());
    let app = opened(&rules, categories()).await;
    edit_first(&app).await;
    act(
        &app,
        change(RuleEditorChange::RemoveLabel { row: 0, label: 0 }),
    )
    .await;
    assert_eq!(app.rule_editor().unwrap().actions[0].labels.len(), 1);

    let mailbox = |text: &str| label_id(LabelAxis::Mailbox, text);
    let filter = MailRule::typed(
        Match::all(Vec::new()),
        vec![Action::AddLabels(BTreeSet::from([mailbox("Label_1")]))],
    );
    let rules = FakeRules::new(vec![filter], engine::gmail().await);
    let gmail = FakeLabels::mailboxes(
        Vec::new(),
        vec![
            Label::new(mailbox("Label_1"), "One"),
            Label::new(mailbox("Label_2"), "Two"),
        ],
    );
    let app = opened(&rules, gmail).await;
    edit_first(&app).await;
    assert!(!app.rule_editor().unwrap().actions[0].can_add_label);
    act(&app, change(RuleEditorChange::AddLabel { row: 0 })).await;
    assert_eq!(app.rule_editor().unwrap().actions[0].labels.len(), 1);
}

#[tokio::test]
async fn a_rule_applying_a_label_the_account_no_longer_lists_keeps_its_kind_in_the_editor() {
    let rules = FakeRules::new(vec![applying(&[category("gone")])], category_vocabulary());
    let app = opened(&rules, FakeLabels::categories(Vec::new(), Vec::new())).await;
    edit_first(&app).await;
    let editor = app.rule_editor().unwrap();
    assert_eq!(editor.actions[0].kind, RuleActionKind::ApplyLabel);
    assert!(
        editor.action_kinds.contains(&RuleActionKind::ApplyLabel),
        "the row's own kind is one of the kinds offered"
    );
    assert_eq!(editor.labels, []);
    // A new row is not offered it: there is nothing to choose.
    act(&app, RulesIntent::Cancel).await;
    act(&app, RulesIntent::New).await;
    assert!(
        !app.rule_editor()
            .unwrap()
            .action_kinds
            .contains(&RuleActionKind::ApplyLabel)
    );
}

#[tokio::test]
async fn a_second_apply_label_row_is_refused() {
    let rules = FakeRules::new(Vec::new(), category_vocabulary());
    let app = opened(&rules, categories()).await;
    act(&app, RulesIntent::New).await;
    act(&app, set_value(0, "invoice")).await;
    let kind = |row, kind| change(RuleEditorChange::SetActionKind { row, kind });
    act(&app, kind(0, RuleActionKind::ApplyLabel)).await;
    act(&app, change(RuleEditorChange::AddAction)).await;
    assert_eq!(app.rule_editor().unwrap().actions.len(), 2);
    act(&app, kind(1, RuleActionKind::ApplyLabel)).await;
    let editor = app.rule_editor().unwrap();
    assert_ne!(editor.actions[1].kind, RuleActionKind::ApplyLabel);
    assert_eq!(editor.actions[0].kind, RuleActionKind::ApplyLabel);
}

#[tokio::test]
async fn each_row_is_offered_the_kinds_it_may_take_and_one_row_holds_the_labels() {
    let rules = FakeRules::new(Vec::new(), category_vocabulary());
    let app = opened(&rules, categories()).await;
    act(&app, RulesIntent::New).await;
    act(&app, set_value(0, "invoice")).await;
    let apply = RuleActionKind::ApplyLabel;
    act(&app, change(RuleEditorChange::AddAction)).await;
    let editor = app.rule_editor().unwrap();
    assert!(editor.actions.iter().all(|row| row.kinds.contains(&apply)));

    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: apply,
        }),
    )
    .await;
    let editor = app.rule_editor().unwrap();
    assert!(
        editor.actions[0].kinds.contains(&apply),
        "a row keeps its own kind"
    );
    assert!(!editor.actions[1].kinds.contains(&apply));
    let rest = |row: usize| -> Vec<_> {
        editor.actions[row]
            .kinds
            .iter()
            .filter(|kind| **kind != apply)
            .collect()
    };
    assert_eq!(rest(0), rest(1));
    assert!(editor.action_kinds.contains(&apply));
}

#[tokio::test]
async fn a_category_is_found_by_its_name_ignoring_case() {
    let rules = FakeRules::new(
        vec![applying(&[category("banking")])],
        category_vocabulary(),
    );
    let app = opened(&rules, categories()).await;
    let page = app.rules_page();
    let label = &page.rules[0].summary.as_ref().unwrap().actions[0].labels[0];
    assert!(label.known);
    assert_eq!(label.look.name, "Banking");
}

#[tokio::test]
async fn a_label_standing_for_the_apps_own_marking_or_not_applicable_is_not_offered() {
    let reserved = |axis, text: &str, name: &str| Label::new(label_id(axis, text), name);
    let gmail = FakeLabels::mailboxes(
        Vec::new(),
        vec![
            reserved(LabelAxis::Mailbox, "Label_1", "Receipts"),
            reserved(LabelAxis::Mailbox, "Label_9", "Writing assistant"),
            reserved(LabelAxis::Mailbox, "Label_8", "Schrijfassistent"),
        ],
    );
    let rules = FakeRules::new(Vec::new(), engine::gmail().await);
    let app = opened(&rules, gmail).await;
    act(&app, RulesIntent::New).await;
    let names: Vec<_> = app
        .rule_editor()
        .unwrap()
        .labels
        .into_iter()
        .map(|look| look.name)
        .collect();
    assert_eq!(names, ["Receipts"]);

    // On a keyword account, the drafted-reply keyword and the protocol's own are not labels.
    let mut support = engine_api::LabelSupport::keywords();
    support.listed = true;
    let keywords = FakeLabels::new(
        support,
        vec![
            reserved(LabelAxis::Keyword, "receipts", "receipts"),
            reserved(LabelAxis::Keyword, "writing-assistant", "writing-assistant"),
            reserved(LabelAxis::Keyword, "$seen", "$seen"),
            reserved(LabelAxis::Keyword, "$junk", "$junk"),
        ],
    );
    let rules = FakeRules::new(
        Vec::new(),
        sieve_vocabulary().with_label_axis(LabelAxis::Keyword),
    );
    let app = opened(&rules, keywords).await;
    act(&app, RulesIntent::New).await;
    let names: Vec<_> = app
        .rule_editor()
        .unwrap()
        .labels
        .into_iter()
        .map(|look| look.name)
        .collect();
    assert_eq!(names, ["receipts"]);
}

fn pair(actions: Vec<Action>) -> MailRule {
    MailRule::typed(Match::default(), actions)
}

fn archive() -> Action {
    Action::FileInto {
        mailbox: RuleMailbox::Role(MailboxRole::Archive),
        copy: false,
    }
}

fn moved_to(text: &str) -> Action {
    Action::FileInto {
        mailbox: RuleMailbox::Id(engine_api::MailboxId::try_from(text).unwrap()),
        copy: false,
    }
}

fn label_action() -> Action {
    Action::AddLabels(BTreeSet::from([label_id(LabelAxis::Mailbox, "Label_1")]))
}

fn reasons(rule: &MailRule, vocabulary: &engine_api::RuleVocabulary) -> Vec<(u32, RuleLossReason)> {
    problems(rule, vocabulary)
        .0
        .iter()
        .filter_map(|loss| match loss.part {
            RulePartView::Action(index) => Some((index, loss.reason)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn only_the_action_lost_to_the_archive_label_limit_says_so() {
    let vocabulary = engine::gmail().await;
    // The archive comes first and keeps its place: the label is what is lost.
    assert_eq!(
        reasons(&pair(vec![archive(), label_action()]), &vocabulary),
        [(1, RuleLossReason::LabelBesideArchive)]
    );
    // The label comes first: the archive is lost.
    assert_eq!(
        reasons(&pair(vec![label_action(), archive()]), &vocabulary),
        [(1, RuleLossReason::LabelBesideArchive)]
    );
    // Moved to a folder, the label is lost to the one-folder limit, and the archive after it is
    // kept: no archive stands beside a label, so the limit of the pair is not the cause.
    let rule = pair(vec![moved_to("Folder_1"), label_action(), archive()]);
    let lost = reasons(&rule, &vocabulary);
    assert_eq!(lost.first().map(|(index, _)| *index), Some(1));
    assert!(
        lost.iter()
            .all(|(_, reason)| *reason != RuleLossReason::LabelBesideArchive),
        "{lost:?}"
    );
    let plan = engine_api::plan_rules(&[rule], &vocabulary, engine_api::PlanMode::Edit);
    assert!(
        plan.outcomes[0]
            .losses
            .iter()
            .any(|loss| loss.part == RulePart::Action(1))
    );
}

#[tokio::test]
async fn graph_offers_apply_label_and_a_new_rule_is_written_as_one_action() {
    let rules = FakeRules::new(Vec::new(), engine::graph().await);
    let app = opened(&rules, categories()).await;
    act(&app, RulesIntent::New).await;
    let editor = app.rule_editor().unwrap();
    assert!(editor.action_kinds.contains(&RuleActionKind::ApplyLabel));
    act(&app, set_value(0, "invoice")).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::ApplyLabel,
        }),
    )
    .await;
    act(&app, set_label(0, 0, "category:work")).await;
    assert!(app.rule_editor().unwrap().can_save);
    act(&app, RulesIntent::Save).await;
    assert_eq!(app.rule_editor(), None);
    let stored = rules.held().rules[0].clone();
    let RuleBody::Typed(typed) = &stored.body else {
        panic!("typed");
    };
    assert_eq!(
        typed.actions,
        [Action::AddLabels(BTreeSet::from([category("work")]))]
    );
}
