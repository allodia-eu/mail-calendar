//! A rule made from a message (`docs/mail-rules.md`, rule 23): the editor opens prefilled with the
//! sender and the folder the message is in, only where its account offers rules.

use std::sync::{Arc, Mutex};

use engine_api::EmailAddress;
use mailcal_rules::{
    RowAction,
    mail_rules::{RuleActionKind, RuleConditionKind, RuleTextOperator},
};

use super::{RulesIntent, act, rule};
use crate::{
    App, Intent, RowRef,
    tests_fakes::{FakeProvider, FakeRules, account, app, message, msg, sieve_vocabulary},
};

/// Two messages from bob on the account `sieve`, which offers rules: `inbox` in the Inbox, `filed`
/// in Archive; and account `plain`, which does not.
async fn fixture() -> App<FakeProvider> {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let from_bob = |id, mailbox| {
        let mut message = message(id, mailbox, "Hello");
        message.envelope.from = vec![EmailAddress::new("bob@example.test")];
        message
    };
    let messages = vec![from_bob("inbox", "a"), from_bob("filed", "archive")];
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![
            account("plain", FakeProvider::with_trash(messages.clone())),
            account(
                "sieve",
                FakeProvider::with_trash(messages).with_rules(rules),
            ),
        ],
        &surfaces,
    );
    Box::pin(app.dispatch(Intent::RefreshMail)).await;
    app
}

fn from_message(account: &str, key: &str) -> RulesIntent {
    RulesIntent::NewFromMessage {
        account: account.to_owned(),
        key: key.to_owned(),
    }
}

#[tokio::test]
async fn a_message_filed_in_a_folder_makes_a_rule_moving_that_folders_mail() {
    let app = fixture().await;
    act(&app, RulesIntent::Opened).await;
    act(&app, from_message("sieve", "filed")).await;

    let editor = app.rule_editor().expect("the editor is open");
    assert!(editor.is_new);
    let from = &editor.conditions[0];
    assert_eq!(from.kind, RuleConditionKind::From);
    assert_eq!(from.operator, Some(RuleTextOperator::Contains));
    assert_eq!(from.values[0].text, "bob@example.test");
    assert_eq!(from.values[0].refusal, None);
    let action = &editor.actions[0];
    assert_eq!(action.kind, RuleActionKind::MoveToFolder);
    assert_eq!(action.folder.as_deref(), Some("archive"));
    assert!(editor.can_save, "sender and folder are all a rule needs");
    assert_eq!(app.rules_page().selected.as_deref(), Some("sieve"));
}

#[tokio::test]
async fn a_message_in_the_inbox_leaves_the_folder_to_choose() {
    let app = fixture().await;
    act(&app, RulesIntent::Opened).await;
    act(&app, from_message("sieve", "inbox")).await;

    let editor = app.rule_editor().expect("the editor is open");
    assert_eq!(editor.conditions[0].values[0].text, "bob@example.test");
    let action = &editor.actions[0];
    assert_eq!(action.kind, RuleActionKind::MoveToFolder);
    assert_eq!(action.folder, None, "moving to the Inbox is no rule");
    assert!(
        !action.needs_folder,
        "not drawn as an error before it is touched"
    );
    assert!(!editor.can_save);
}

#[tokio::test]
async fn the_page_need_not_be_open_nor_the_account_the_one_shown() {
    let app = fixture().await;
    // Never opened: the first need asks, and nothing is read.
    assert!(!app.rules_offered("sieve"));
    app.run_offer_asks().await;
    assert!(app.rules_offered("sieve"));
    assert!(!app.rules_offered("plain"));

    act(&app, from_message("sieve", "filed")).await;
    assert!(app.rule_editor().is_some());
    assert_eq!(app.rules_page().selected.as_deref(), Some("sieve"));
}

#[tokio::test]
async fn an_account_that_offers_no_rules_opens_nothing() {
    let app = fixture().await;
    act(&app, RulesIntent::Opened).await;
    act(&app, from_message("plain", "inbox")).await;
    assert_eq!(app.rule_editor(), None);
    act(&app, from_message("sieve", "missing")).await;
    assert_eq!(app.rule_editor(), None, "a message that is gone");
}

#[tokio::test]
async fn the_row_menu_offers_create_rule_only_where_the_account_offers_rules() {
    let app = fixture().await;
    let item = |account: &str| {
        app.row_menu(&[RowRef::Message(msg(account, "inbox"))])
            .sections
            .into_iter()
            .flatten()
            .find(|item| item.action == RowAction::CreateRule)
    };
    act(&app, RulesIntent::Opened).await;

    let offered = item("sieve").expect("offered");
    assert!(offered.enabled);
    assert_eq!(offered.target.expect("one message").key, "inbox");
    assert_eq!(item("plain"), None, "left out, not disabled");
}

#[tokio::test]
async fn an_editor_already_open_stays_and_a_read_in_progress_refuses_nothing() {
    let app = fixture().await;
    act(&app, RulesIntent::Opened).await;
    act(&app, RulesIntent::New).await;
    let before = app.rule_editor().expect("a new rule is open");
    act(&app, from_message("sieve", "filed")).await;
    assert_eq!(
        app.rule_editor(),
        Some(before),
        "the open editor is left as it was"
    );

    act(&app, RulesIntent::Cancel).await;
    assert!(
        app.rules_intent(from_message("sieve", "filed")),
        "queued behind any read"
    );
    app.run_rules().await;
    assert!(app.rule_editor().is_some());
}
