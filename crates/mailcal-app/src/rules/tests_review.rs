//! What a save writes on, what it calls saved, which rule it finds again, and what the page shows
//! as accounts come and go: the cases a change elsewhere, a twin rule or a reconnect could get
//! wrong.

use std::sync::Arc;

use engine_api::{AccountId, MailRule, RuleName};
use mailcal_rules::mail_rules::{RuleActionKind, RuleElsewhere, RulesListState, RulesResult};

use super::{
    super::{RuleConditionList, RuleEditorChange},
    RulesIntent, act,
    editor::{change, set_value},
    fixture, id, rule,
};
use crate::tests_fakes::{FakeProvider, FakeRules, account, sieve_vocabulary};

fn elsewhere(app: &crate::App<FakeProvider>) -> Option<RulesResult> {
    app.rule_editor()?.outcome.map(|outcome| outcome.result)
}

/// A rule that marks mail read, with no name: what a Gmail filter is.
fn unnamed(subject: &str) -> MailRule {
    let mut unnamed = rule(subject);
    unnamed.name = None;
    unnamed
}

#[tokio::test]
async fn a_save_after_the_rules_were_read_again_meets_the_guard_rather_than_writing_over() {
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
    // Removed elsewhere, and read again as the account reconnects.
    rules.changed_elsewhere(vec![rule("news")]);
    app.add_account_deferred(account(
        "sieve",
        FakeProvider::new().with_rules(Arc::clone(&rules)),
    ))
    .await;
    app.run_rules().await;

    act(&app, RulesIntent::Save).await;

    assert_eq!(
        rules.held().writes.len(),
        0,
        "the guard answered, nothing was written"
    );
    let removed = RuleElsewhere::Removed;
    assert_eq!(
        elsewhere(&app),
        Some(RulesResult::ChangedElsewhere { edited: removed })
    );
}

#[tokio::test]
async fn a_rule_equal_to_one_already_there_is_not_taken_as_saved() {
    let rules = FakeRules::new(vec![unnamed("a"), unnamed("b")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    // The second edited to say what the first does.
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    act(&app, set_value(0, "a")).await;
    rules.changed_elsewhere(vec![unnamed("a"), unnamed("b"), unnamed("c")]);

    act(&app, RulesIntent::Save).await;
    assert!(
        app.rule_editor().is_some(),
        "not saved: the copy was there already"
    );
    act(&app, RulesIntent::Save).await;

    assert_eq!(rules.held().writes.len(), 1);
    assert_eq!(rules.held().rules.len(), 3);
}

#[tokio::test]
async fn a_new_rule_equal_to_one_already_there_is_still_added() {
    let rules = FakeRules::new(vec![unnamed("a")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(
        &app,
        change(RuleEditorChange::SetConditionKind {
            list: RuleConditionList::Conditions,
            row: 0,
            kind: mailcal_rules::mail_rules::RuleConditionKind::Subject,
        }),
    )
    .await;
    act(&app, set_value(0, "a")).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::MarkRead,
        }),
    )
    .await;
    rules.changed_elsewhere(vec![unnamed("a"), unnamed("b")]);

    act(&app, RulesIntent::Save).await;
    act(&app, RulesIntent::Save).await;

    assert_eq!(rules.held().rules.len(), 3, "added beside its twin");
}

#[tokio::test]
async fn a_renamed_rule_is_not_mistaken_for_its_unchanged_twin() {
    let named = |name: &str| rule("spam").named(RuleName::new(name).unwrap());
    let rules = FakeRules::new(vec![named("Spam-1"), named("Spam-2")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    act(&app, set_value(0, "spam offers")).await;
    rules.changed_elsewhere(vec![named("Spam-1"), named("Spam-3")]);

    act(&app, RulesIntent::Save).await;
    let changed = RuleElsewhere::Changed;
    assert_eq!(
        elsewhere(&app),
        Some(RulesResult::ChangedElsewhere { edited: changed })
    );
    act(&app, RulesIntent::Save).await;

    let written = rules.held().writes[0].clone();
    assert_eq!(
        written[0].name,
        Some(RuleName::new("Spam-1").unwrap()),
        "the twin is kept"
    );
    assert_eq!(written.len(), 2);
}

#[tokio::test]
async fn asking_another_account_holds_nothing_and_a_closed_page_asks_nobody() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    app.add_account_deferred(account("plain", FakeProvider::new()))
        .await;
    let page = app.rules_page();
    assert!(
        !page.held,
        "a recheck of another account holds the shown one's rows"
    );
    assert_eq!(page.work, None, "nor shows its refresh running");
    app.run_rules().await;
    assert_eq!(
        rules.held().reads,
        1,
        "the shown account was not read again for it"
    );

    app.rules_page_closed();
    app.add_account_deferred(account(
        "sieve",
        FakeProvider::new().with_rules(Arc::clone(&rules)),
    ))
    .await;
    app.run_rules().await;
    assert_eq!(rules.held().reads, 1, "closed, a reconnect reads nothing");
}

#[tokio::test]
async fn the_shown_account_going_shows_another_by_rule_3_at_once() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    assert_eq!(app.rules_page().selected.as_deref(), Some("sieve"));

    app.remove_account(&AccountId::try_from("sieve").unwrap())
        .await;
    app.run_rules().await;

    let page = app.rules_page();
    assert_eq!(page.selected.as_deref(), Some("plain"));
    assert_eq!(page.state, RulesListState::NotOffered);
}

#[tokio::test]
async fn the_shown_account_stopping_mail_shows_another() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    let mut calendar_only = account("sieve", FakeProvider::new().with_rules(rules));
    calendar_only.uses_mail = false;
    app.add_account_deferred(calendar_only).await;
    app.run_rules().await;

    assert_eq!(app.rules_page().selected.as_deref(), Some("plain"));
}

#[tokio::test]
async fn an_outcome_handed_to_the_page_by_cancel_names_no_editor_s_rule() {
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

    assert!(app.rules_intent(RulesIntent::Save));
    app.rules_intent(RulesIntent::Cancel);
    app.run_rules().await;

    assert_eq!(app.rule_editor(), None);
    let untouched = RuleElsewhere::Untouched;
    assert_eq!(
        app.rules_page().outcome.unwrap().result,
        RulesResult::ChangedElsewhere { edited: untouched }
    );
}

#[tokio::test]
async fn focus_goes_back_to_the_rule_saved_whose_key_outlives_the_read() {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    let before = app.rules_page();
    assert_eq!(before.focus_after_editor, None);

    act(
        &app,
        RulesIntent::Toggle {
            rule: id(&before, 0),
        },
    )
    .await;
    assert_eq!(
        app.rules_page().rules[1].key,
        before.rules[1].key,
        "same rule, same key"
    );
    assert_ne!(app.rules_page().rules[1].id, before.rules[1].id);

    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    act(&app, RulesIntent::Cancel).await;
    assert_eq!(
        app.rules_page().focus_after_editor,
        Some(before.rules[1].key.clone())
    );

    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    act(&app, set_value(0, "bank statement")).await;
    act(&app, RulesIntent::Save).await;
    let page = app.rules_page();
    assert_eq!(page.focus_after_editor, Some(page.rules[1].key.clone()));

    act(&app, RulesIntent::New).await;
    act(&app, RulesIntent::Cancel).await;
    assert_eq!(
        app.rules_page().focus_after_editor,
        None,
        "focus goes to New"
    );
}
