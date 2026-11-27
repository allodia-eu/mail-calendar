//! What the page holds, the core refuses: an intent a held control would send does nothing. And
//! the accounts the page shows: none used for mail, one not dialled yet, one connecting while the
//! page is open.

use std::sync::{Arc, Mutex};

use engine_api::{AccountId, EmailAddress};
use mailcal_viewmodel::rules::{RulesListState, RulesOffer};

use super::{RulesIntent, act, fixture, id, rule};
use crate::{
    Account,
    tests_fakes::{FakeProvider, FakeRules, account, app, sieve_vocabulary},
};

#[tokio::test]
async fn no_account_used_for_mail_says_so_rather_than_loading() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(Vec::new(), &surfaces);

    act(&app, RulesIntent::Opened).await;

    let page = app.rules_page();
    assert_eq!(page.state, RulesListState::NoAccounts);
    assert_eq!(page.selected, None);
}

#[tokio::test]
async fn a_row_change_is_refused_while_a_read_runs_or_waits() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    let row = id(&app.rules_page(), 0);

    assert!(app.rules_intent(RulesIntent::Refresh));
    assert!(app.rules_page().held);
    assert!(
        !app.rules_page().picker_held,
        "a read leaves the picker free"
    );
    assert!(!app.rules_intent(RulesIntent::Toggle { rule: row.clone() }));
    assert!(!app.rules_intent(RulesIntent::Edit { rule: row }));
    app.run_rules().await;

    assert_eq!(rules.held().writes.len(), 0);
    assert_eq!(
        app.rules_page().outcome,
        None,
        "no change was made, so none is said"
    );
    assert_eq!(app.rule_editor(), None);
}

#[tokio::test]
async fn nothing_else_is_accepted_while_a_change_is_written_or_the_editor_is_open() {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    let page = app.rules_page();

    assert!(app.rules_intent(RulesIntent::Toggle { rule: id(&page, 0) }));
    assert!(app.rules_page().picker_held);
    let plain = RulesIntent::SelectAccount {
        account: "plain".to_owned(),
    };
    assert!(!app.rules_intent(plain.clone()));
    assert!(!app.rules_intent(RulesIntent::Edit { rule: id(&page, 1) }));
    assert!(!app.rules_intent(RulesIntent::New));
    app.run_rules().await;
    assert_eq!(app.rules_page().selected.as_deref(), Some("sieve"));
    assert_eq!(app.rule_editor(), None);

    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    let page = app.rules_page();
    assert!(page.held && page.picker_held);
    assert!(!app.rules_intent(RulesIntent::Refresh));
    assert!(!app.rules_intent(plain));
    assert!(!app.rules_intent(RulesIntent::Delete { rule: id(&page, 0) }));
    assert_eq!(rules.held().writes.len(), 1);
}

#[tokio::test]
async fn an_account_not_dialled_yet_is_not_known_and_one_without_a_mailbox_not_connected() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let placeholder = |id: &str, dialled: bool| Account {
        id: AccountId::try_from(id).unwrap(),
        providers: Vec::<FakeProvider>::new().into(),
        calendar_provider: None,
        meetings: None,
        contact_providers: Vec::new(),
        identity: EmailAddress::new(format!("me@{id}.local")),
        dialled,
        uses_mail: true,
    };
    let app = app(
        vec![placeholder("waiting", false), placeholder("down", true)],
        &surfaces,
    );

    act(&app, RulesIntent::Opened).await;

    let page = app.rules_page();
    let offers: Vec<_> = page.accounts.iter().map(|a| a.offer).collect();
    assert_eq!(offers, [RulesOffer::NotKnownYet, RulesOffer::NotConnected]);
    assert_eq!(
        page.state,
        RulesListState::Loading,
        "the first is not dialled yet"
    );
    act(
        &app,
        RulesIntent::SelectAccount {
            account: "down".to_owned(),
        },
    )
    .await;
    assert_eq!(app.rules_page().state, RulesListState::NotConnected);
}

#[tokio::test]
async fn an_account_that_connects_while_the_page_is_open_is_asked_and_read_again() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    assert_eq!(app.rules_page().rules.len(), 1);
    rules.changed_elsewhere(vec![rule("news"), rule("bank")]);

    // The account dials again, as after a sign-in or a lost connection.
    app.add_account_deferred(account(
        "sieve",
        FakeProvider::new().with_rules(Arc::clone(&rules)),
    ))
    .await;
    app.run_rules().await;

    assert_eq!(app.rules_page().rules.len(), 2, "read again");
}

#[tokio::test]
async fn an_account_added_while_the_page_is_open_is_asked_whether_it_offers_rules() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("plain", FakeProvider::new())], &surfaces);
    act(&app, RulesIntent::Opened).await;
    let rules = FakeRules::new(Vec::new(), sieve_vocabulary());

    app.add_account_deferred(account("sieve", FakeProvider::new().with_rules(rules)))
        .await;
    app.run_rules().await;

    let offers: Vec<_> = app.rules_page().accounts.iter().map(|a| a.offer).collect();
    assert_eq!(offers, [RulesOffer::NotOffered, RulesOffer::Offered]);
}

#[tokio::test]
async fn cancel_while_a_save_runs_closes_the_editor_when_it_ends_and_the_page_says_why() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules
        .held()
        .write_failures
        .push_back(engine_provider::ProviderError::retryable("down"));
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;

    assert!(app.rules_intent(RulesIntent::Save));
    app.rules_intent(RulesIntent::Cancel);
    assert!(
        app.rule_editor().unwrap().closing,
        "open until the save ends"
    );
    app.run_rules().await;

    assert_eq!(app.rule_editor(), None);
    let refused = mailcal_viewmodel::rules::RulesResult::Refused {
        failure: mailcal_viewmodel::rules::RulesFailure::Unreachable,
    };
    assert_eq!(app.rules_page().outcome.unwrap().result, refused);
}

#[tokio::test]
async fn an_outcome_said_in_the_editor_is_not_said_again_on_the_page() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules
        .held()
        .write_failures
        .push_back(engine_provider::ProviderError::retryable("down"));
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
    assert!(app.rule_editor().unwrap().outcome.is_some());
    assert_eq!(app.rules_page().outcome, None);
    act(&app, RulesIntent::Cancel).await;

    assert_eq!(
        app.rules_page().outcome,
        None,
        "cancelled, nothing is said twice"
    );
}

#[tokio::test]
async fn what_the_editor_offers_to_add_is_decided_in_the_core() {
    let vocabulary = sieve_vocabulary().without(engine_core::rules::RuleFeature::Except);
    let rules = FakeRules::new(Vec::new(), vocabulary);
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;

    let editor = app.rule_editor().unwrap();
    assert!(editor.can_add_condition && editor.can_add_action);
    assert!(!editor.can_add_exception);
    assert!(!editor.conditions[0].in_kb);
    assert!(!editor.actions[0].can_add_address);
}
