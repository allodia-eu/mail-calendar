//! A change pressed while the page opens, an editor left open by this app's own write or by an
//! account that went, focus after a rule stored otherwise than written, a twin lost elsewhere, and
//! the work an account takes with it when it goes.

use std::sync::{Arc, Mutex};

use engine_api::{AccountId, EmailAddress, ProviderError, TextOp, TextTest};
use mailcal_rules::mail_rules::{RuleElsewhere, RuleKept, RulesListState, RulesResult};

use super::{RulesIntent, act, editor::set_value, fixture, id, rule};
use crate::{
    Account,
    tests_fakes::{FakeProvider, FakeRules, account, app, sieve_vocabulary},
};

#[tokio::test]
async fn a_change_pressed_while_the_page_opens_is_refused_not_dropped() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    let row = id(&app.rules_page(), 0);

    assert!(app.rules_intent(RulesIntent::Opened));
    assert!(
        app.rules_page().held,
        "the shown account's rules wait to be read"
    );
    assert!(!app.rules_intent(RulesIntent::Toggle { rule: row.clone() }));
    app.run_rules().await;
    assert_eq!(
        app.rules_page().outcome,
        None,
        "nothing was said changed elsewhere"
    );

    // The shown account dialling again holds the rows as well: a change sent then is refused.
    app.add_account_deferred(account(
        "sieve",
        FakeProvider::new().with_rules(Arc::clone(&rules)),
    ))
    .await;
    assert!(app.rules_page().held);
    let row = id(&app.rules_page(), 0);
    assert!(!app.rules_intent(RulesIntent::Toggle { rule: row }));
    app.run_rules().await;
    assert_eq!(rules.held().writes.len(), 0);
}

#[tokio::test]
async fn an_editor_left_open_by_its_own_write_works_on_what_that_write_left() {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    rules.held().not_kept.push(1);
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

    act(&app, RulesIntent::Save).await;
    let editor = app
        .rule_editor()
        .expect("open: the account did not keep it");
    let RulesResult::Saved { not_kept } = editor.outcome.unwrap().result else {
        panic!("written");
    };
    assert_eq!(not_kept[0].kept, RuleKept::NotKept);
    assert!(editor.is_new, "the write left it out, so Save adds it");

    act(&app, RulesIntent::Save).await;
    assert_eq!(
        app.rule_editor(),
        None,
        "saved, with no conflict with its own write"
    );
    assert_eq!(rules.held().writes.len(), 2);
    assert_eq!(rules.held().rules.len(), 2);
}

#[tokio::test]
async fn an_account_no_longer_used_for_mail_closes_the_editor_on_it_and_says_so() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;

    let mut calendar_only = account("sieve", FakeProvider::new().with_rules(rules));
    calendar_only.uses_mail = false;
    app.add_account_deferred(calendar_only).await;
    app.run_rules().await;

    assert_eq!(app.rule_editor(), None);
    let page = app.rules_page();
    assert_eq!(page.selected.as_deref(), Some("plain"));
    assert_eq!(page.outcome.unwrap().result, RulesResult::AccountGone);
}

#[tokio::test]
async fn focus_goes_to_where_a_rule_was_written_when_the_server_stored_it_otherwise() {
    let reduced = rule("bank").disabled();
    let mut approximated = rule("bank");
    approximated.body = words("bank statement");
    for stored in [reduced, approximated] {
        let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
        rules.held().stored_as.push((1, stored));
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

        act(&app, RulesIntent::Save).await;

        let page = app.rules_page();
        assert_eq!(page.focus_after_editor, Some(page.rules[1].key.clone()));
    }
}

/// A body that tests the subject by words, as Gmail stores a subject test.
fn words(subject: &str) -> engine_api::RuleBody {
    let mut stored = rule("bank");
    if let engine_api::RuleBody::Typed(typed) = &mut stored.body {
        typed.when = engine_api::Match::all(vec![engine_api::Condition::Header {
            field: engine_api::HeaderField::Subject,
            test: TextTest::new(TextOp::Words, vec![subject.to_owned()]).unwrap(),
        }]);
    }
    stored.body
}

#[tokio::test]
async fn a_landed_write_stored_otherwise_is_replaced_not_added_twice() {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    {
        let mut held = rules.held();
        held.write_failures
            .push_back(ProviderError::retryable("the answer was lost"));
        held.stored_anyway = true;
        let mut approximated = rule("bank");
        approximated.body = words("bank statement");
        held.stored_as.push((1, approximated));
    }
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

    act(&app, RulesIntent::Save).await;
    act(&app, RulesIntent::Save).await;
    act(&app, RulesIntent::Save).await;

    assert_eq!(
        rules.held().rules.len(),
        2,
        "found again by its name and replaced"
    );
}

#[tokio::test]
async fn one_of_two_twins_removed_elsewhere_is_never_taken_for_the_other() {
    let mut twin = rule("x");
    twin.name = None;
    let rules = FakeRules::new(vec![twin.clone(), twin.clone()], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    act(&app, set_value(0, "y")).await;
    rules.changed_elsewhere(vec![twin]);

    act(&app, RulesIntent::Save).await;

    let removed = RuleElsewhere::Removed;
    let outcome = app.rule_editor().unwrap().outcome.unwrap().result;
    assert_eq!(outcome, RulesResult::ChangedElsewhere { edited: removed });
}

#[tokio::test]
async fn the_shown_account_going_takes_its_queued_work_and_reads_the_next_one() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::SelectAccount {
            account: "plain".to_owned(),
        },
    )
    .await;
    act(
        &app,
        RulesIntent::SelectAccount {
            account: "sieve".to_owned(),
        },
    )
    .await;
    assert!(app.rules_intent(RulesIntent::Toggle {
        rule: id(&app.rules_page(), 0)
    }));

    app.remove_account(&AccountId::try_from("sieve").unwrap())
        .await;
    assert_eq!(
        app.rules_page().work,
        Some(mailcal_rules::mail_rules::RulesWork::Reading),
        "the next account is read though it was read before"
    );
    app.run_rules().await;

    assert_eq!(
        rules.held().writes.len(),
        0,
        "its queued change went with it"
    );
    let page = app.rules_page();
    assert_eq!(page.selected.as_deref(), Some("plain"));
    assert_eq!(page.outcome, None);
}

#[tokio::test]
async fn choosing_an_account_not_dialled_when_it_was_asked_reads_it() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let waiting = Account {
        id: AccountId::try_from("waiting").unwrap(),
        providers: Vec::<FakeProvider>::new().into(),
        calendar_provider: None,
        meetings: None,
        contact_providers: Vec::new(),
        identity: EmailAddress::new("me@waiting.local"),
        dialled: false,
        uses_mail: true,
    };
    let app = app(
        vec![waiting, account("plain", FakeProvider::new())],
        &surfaces,
    );
    act(&app, RulesIntent::Opened).await;
    assert_eq!(app.rules_page().state, RulesListState::Loading);
    act(
        &app,
        RulesIntent::SelectAccount {
            account: "plain".to_owned(),
        },
    )
    .await;

    // It dials while another is shown: asked again, and not read, since it is not shown.
    app.add_account_deferred(account(
        "waiting",
        FakeProvider::new().with_rules(Arc::clone(&rules)),
    ))
    .await;
    app.run_rules().await;
    assert_eq!(rules.held().reads, 0);

    assert!(app.rules_intent(RulesIntent::SelectAccount {
        account: "waiting".to_owned()
    }));
    app.run_rules().await;
    assert_eq!(rules.held().reads, 1);
    assert_eq!(app.rules_page().state, RulesListState::Listed);
}

#[tokio::test]
async fn focus_goes_back_to_the_twin_the_editor_was_opened_on() {
    let rules = FakeRules::new(vec![rule("x"), rule("news"), rule("x")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 2),
        },
    )
    .await;

    act(&app, RulesIntent::Cancel).await;

    let page = app.rules_page();
    assert_eq!(page.focus_after_editor, Some(page.rules[2].key.clone()));
}

#[tokio::test]
async fn a_held_save_shows_every_refusal_a_fresh_field_held_back() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(
        &app,
        super::editor::change(super::super::RuleEditorChange::AddValue {
            list: super::super::RuleConditionList::Conditions,
            row: 0,
        }),
    )
    .await;
    let editor = app.rule_editor().unwrap();
    assert!(
        editor.conditions[0]
            .values
            .iter()
            .all(|v| v.refusal.is_none())
    );
    assert!(!editor.can_save);

    assert!(
        !app.rules_intent(RulesIntent::Save),
        "a held Save queues nothing, so nothing is started"
    );
    let editor = app.rule_editor().unwrap();
    let refused = Some(mailcal_rules::mail_rules::RuleValueRefusal::Empty);
    assert!(
        editor.conditions[0]
            .values
            .iter()
            .all(|v| v.refusal == refused)
    );
    assert!(!editor.can_save);
    assert_eq!(rules.held().writes.len(), 0);
}

#[tokio::test]
async fn focus_is_pending_while_the_rules_a_save_wrote_are_read_again() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    act(&app, set_value(0, "bank")).await;
    // The read after the write asks the vocabulary first: held there, the editor has closed and
    // the rule written is not listed yet.
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    rules.held().asking = Some(Arc::clone(&gate));

    assert!(app.rules_intent(RulesIntent::Save));
    let run = app.run_rules();
    let meanwhile = async {
        while rules.held().writes.is_empty() || app.rule_editor().is_some() {
            tokio::task::yield_now().await;
        }
        let page = app.rules_page();
        assert!(!page.editor_open);
        assert!(page.focus_pending, "the page waits for the re-list");
        assert_eq!(page.focus_after_editor, None, "and names no row, nor New");
        gate.add_permits(1);
    };
    tokio::join!(run, meanwhile);

    let page = app.rules_page();
    assert!(!page.focus_pending);
    assert_eq!(page.rules.len(), 2);
    assert_eq!(page.focus_after_editor, Some(page.rules[1].key.clone()));
}
