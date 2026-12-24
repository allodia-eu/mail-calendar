//! Settings → Rules over a fake account's rules: which accounts offer them, the listing and its
//! rows, and the changes a row makes. The editor's are in `tests_editor.rs`.

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

use engine_api::{
    Action, Condition, HeaderField, Keyword, Loss, LossReason, MailRule, Match, ProviderError,
    RawRule, RuleFeature, RuleOrigin, RulePart, RuleSyntax, RulesActivation, SystemKeyword, TextOp,
    TextTest,
};
use mailcal_rules::mail_rules::{
    RuleConditionKind, RuleElsewhere, RuleKept, RuleLossReason, RulePartView, RuleSizeUnit,
    RulesChangeKind, RulesFailure, RulesListState, RulesOffer, RulesResult, RulesView, RulesWork,
};

use super::RulesIntent;
use crate::{
    App, Surface,
    tests_fakes::{FakeProvider, FakeRules, account, app, sieve_vocabulary},
};

#[path = "tests_asks.rs"]
mod asks;
#[path = "tests_drain.rs"]
mod drain;
#[path = "tests_editor.rs"]
mod editor;
#[path = "tests_filing.rs"]
mod filing;
#[path = "tests_holds.rs"]
mod holds;
#[path = "tests_labels.rs"]
mod labels;
#[path = "tests_labels_edit.rs"]
mod labels_edit;
#[path = "tests_message.rs"]
mod message;
#[path = "tests_plain.rs"]
mod plain;
#[path = "tests_races.rs"]
mod races;
#[path = "tests_refind.rs"]
mod refind;
#[path = "tests_review.rs"]
mod review;
#[path = "tests_sizes.rs"]
mod sizes;
#[path = "tests_switch.rs"]
mod switch;

/// Where a rule was read from: the fake numbers each version of its script from 1.
#[expect(
    clippy::unnecessary_wraps,
    reason = "compared with `MailRule::origin`, which is an `Option`"
)]
pub(super) fn origin(script: u64, index: usize) -> Option<RuleOrigin> {
    Some(RuleOrigin::ScriptSegment { script, index })
}

/// A rule marking mail whose subject contains `subject` read, named after it.
pub(super) fn rule(subject: &str) -> MailRule {
    MailRule::typed(
        Match::all(vec![Condition::Header {
            field: HeaderField::Subject,
            test: TextTest::new(TextOp::Contains, vec![subject.to_owned()]).unwrap(),
        }]),
        vec![Action::AddKeywords(BTreeSet::from([Keyword::system(
            SystemKeyword::Seen,
        )]))],
    )
    .named(engine_api::RuleName::new(subject).unwrap())
}

/// An app over an account without rules (`plain`, as a shared mailbox or a server without
/// ManageSieve is) and one holding `rules` (`sieve`), and the surfaces it signalled.
pub(super) fn fixture(rules: &Arc<FakeRules>) -> (App<FakeProvider>, Arc<Mutex<Vec<Surface>>>) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![
            account("plain", FakeProvider::new()),
            account("sieve", FakeProvider::new().with_rules(Arc::clone(rules))),
        ],
        &surfaces,
    );
    (app, surfaces)
}

/// Applies `intent` and runs what it queued to its end.
pub(super) async fn act(app: &App<FakeProvider>, intent: RulesIntent) {
    if app.rules_intent(intent) {
        app.run_rules().await;
    }
}

pub(super) fn id(page: &RulesView, index: usize) -> String {
    page.rules[index].id.clone()
}

#[tokio::test]
async fn the_first_account_offering_rules_is_shown_with_its_rules() {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    let (app, surfaces) = fixture(&rules);
    assert_eq!(app.rules_page().state, RulesListState::Loading);

    act(&app, RulesIntent::Opened).await;

    let page = app.rules_page();
    assert!(surfaces.lock().unwrap().contains(&Surface::Rules));
    let offers: Vec<_> = page.accounts.iter().map(|a| a.offer).collect();
    assert_eq!(offers, [RulesOffer::NotOffered, RulesOffer::Offered]);
    assert_eq!(page.selected.as_deref(), Some("sieve"));
    assert_eq!(page.state, RulesListState::Listed);
    assert_eq!(page.work, None);
    assert!(page.can_add);
    let row = &page.rules[0];
    assert_eq!(row.name.as_deref(), Some("news"));
    let summary = row.summary.as_ref().unwrap();
    assert_eq!(summary.conditions[0].kind, Some(RuleConditionKind::Subject));
    assert_eq!(summary.conditions[0].values, ["news"]);
    assert!(row.can_edit && row.can_toggle && row.can_reorder && row.can_delete);
    assert!(row.first && !row.last && page.rules[1].last);
}

#[tokio::test]
async fn an_account_without_rules_says_so() {
    // A shared mailbox's provider offers none: its rules would be its owner's.
    let rules = FakeRules::new(Vec::new(), sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    act(
        &app,
        RulesIntent::SelectAccount {
            account: "plain".to_owned(),
        },
    )
    .await;

    let page = app.rules_page();
    assert_eq!(page.state, RulesListState::NotOffered);
    assert_eq!(page.rules, []);
    assert!(!page.can_add);
    act(&app, RulesIntent::New).await;
    assert_eq!(app.rule_editor(), None);
}

#[tokio::test]
async fn toggle_move_and_delete_write_the_rules_as_read() {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    act(
        &app,
        RulesIntent::Toggle {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    assert!(!rules.held().rules[0].enabled);
    // Every rule goes back saying where it was read from, so the script is copied, not rewritten.
    let origins = |write: usize| -> Vec<_> {
        rules.held().writes[write]
            .iter()
            .map(|rule| rule.origin)
            .collect()
    };
    assert_eq!(origins(0), [origin(1, 0), origin(1, 1)]);
    let page = app.rules_page();
    assert!(!page.rules[0].enabled, "read again after the write");
    let outcome = page.outcome.unwrap();
    assert_eq!(outcome.change, RulesChangeKind::Toggle);
    assert_eq!(
        outcome.result,
        RulesResult::Saved {
            not_kept: Vec::new()
        }
    );

    act(
        &app,
        RulesIntent::MoveDown {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    let names = |app: &App<FakeProvider>| -> Vec<_> {
        app.rules_page()
            .rules
            .iter()
            .map(|r| r.name.clone().unwrap())
            .collect()
    };
    assert_eq!(names(&app), ["bank", "news"]);
    assert_eq!(origins(1), [origin(2, 1), origin(2, 0)]);

    act(
        &app,
        RulesIntent::MoveUp {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    assert_eq!(names(&app), ["bank", "news"], "the first cannot move up");

    act(
        &app,
        RulesIntent::Delete {
            rule: id(&app.rules_page(), 1),
        },
    )
    .await;
    assert_eq!(names(&app), ["bank"]);
    assert_eq!(rules.held().writes.len(), 3);
    assert_eq!(origins(2), [origin(3, 0)]);
}

#[tokio::test]
async fn while_a_change_is_written_no_other_is_accepted() {
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    let page = app.rules_page();

    assert!(app.rules_intent(RulesIntent::Toggle { rule: id(&page, 0) }));
    assert!(!app.rules_intent(RulesIntent::Delete { rule: id(&page, 1) }));
    assert!(!app.rules_intent(RulesIntent::Refresh));
    assert_eq!(
        app.rules_page().work,
        Some(RulesWork::Writing {
            change: RulesChangeKind::Toggle,
            rule: Some(id(&page, 0)),
        })
    );
    app.run_rules().await;

    assert_eq!(rules.held().writes.len(), 1);
    assert_eq!(app.rules_page().rules.len(), 2);
    // The listing was read again, so the ids it gave name nothing now.
    act(&app, RulesIntent::Delete { rule: id(&page, 1) }).await;
    assert_eq!(rules.held().writes.len(), 1);
}

#[tokio::test]
async fn a_rule_made_elsewhere_can_be_moved_switched_and_deleted_but_not_edited() {
    let opaque = MailRule::opaque(
        RawRule::new(RuleSyntax::Sieve, "if true { keep; }")
            .requiring(Vec::new())
            .sending_no_mail(),
    );
    let glob = MailRule::typed(
        Match::all(vec![Condition::Header {
            field: HeaderField::Subject,
            test: TextTest::new(TextOp::Matches, vec!["*sale*".to_owned()]).unwrap(),
        }]),
        vec![Action::Discard],
    );
    let vocabulary = sieve_vocabulary()
        .with(
            RuleFeature::SubjectText(TextOp::Matches),
            engine_api::Support::Exact,
        )
        .with_opaque(RuleSyntax::Sieve, Vec::new());
    let rules = FakeRules::new(vec![opaque, glob], vocabulary);
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    let page = app.rules_page();
    let (kept, glob) = (&page.rules[0], &page.rules[1]);
    assert!(kept.made_elsewhere && kept.summary.is_none());
    assert!(!kept.can_edit && !kept.can_toggle, "its text runs it");
    assert!(kept.can_reorder && kept.can_delete);
    assert!(glob.made_elsewhere && !glob.can_edit && glob.can_toggle);
    let condition = &glob.summary.as_ref().unwrap().conditions[0];
    assert_eq!(
        condition.kind, None,
        "an operator the editor does not offer"
    );

    act(&app, RulesIntent::Edit { rule: id(&page, 1) }).await;
    assert_eq!(app.rule_editor(), None);
    act(&app, RulesIntent::MoveDown { rule: id(&page, 0) }).await;
    assert!(
        app.rules_page().rules[1].summary.is_none(),
        "moved, and kept"
    );
}

#[tokio::test]
async fn a_read_only_rule_offers_nothing() {
    let rules = FakeRules::new(vec![rule("news").read_only()], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    let row = &app.rules_page().rules[0];
    assert!(row.read_only && !row.made_elsewhere);
    assert!(!(row.can_edit || row.can_toggle || row.can_reorder || row.can_delete));
}

#[tokio::test]
async fn rules_stored_but_not_running_say_so() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules.held().activation = RulesActivation::Inactive;
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    assert!(app.rules_page().inactive);
}

#[tokio::test]
async fn a_failed_read_says_why_and_is_asked_again() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules.held().read_failures.extend([
        ProviderError::retryable("down"),
        ProviderError::authentication("no"),
    ]);
    let (app, _) = fixture(&rules);

    act(&app, RulesIntent::Opened).await;
    assert_eq!(
        app.rules_page().state,
        RulesListState::Failed(RulesFailure::Unreachable)
    );
    act(&app, RulesIntent::Refresh).await;
    assert_eq!(
        app.rules_page().state,
        RulesListState::Failed(RulesFailure::SignIn)
    );
    act(&app, RulesIntent::Refresh).await;
    assert_eq!(app.rules_page().state, RulesListState::Listed);
}

#[tokio::test]
async fn a_receipt_says_what_was_not_kept_whole_and_nothing_nobody_asked_for() {
    // No order: every write of two rules loses theirs, which nobody here asked for.
    let vocabulary = sieve_vocabulary().without(RuleFeature::Order);
    let rules = FakeRules::new(vec![rule("news"), rule("bank")], vocabulary);
    rules.held().extra_losses.push((
        1,
        Loss::new(RulePart::Action(0), LossReason::ForwardNotAllowed),
    ));
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    assert!(!app.rules_page().rules[0].can_reorder);

    act(
        &app,
        RulesIntent::Toggle {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;

    let RulesResult::Saved { not_kept } = app.rules_page().outcome.unwrap().result else {
        panic!("written");
    };
    assert_eq!(not_kept.len(), 1);
    assert_eq!(not_kept[0].position, 1);
    assert_eq!(not_kept[0].name.as_deref(), Some("bank"));
    assert_eq!(not_kept[0].kept, RuleKept::Reduced);
    assert_eq!(not_kept[0].losses[0].part, RulePartView::Action(0));
    assert_eq!(
        not_kept[0].losses[0].reason,
        RuleLossReason::ForwardNotAllowed
    );
}

#[tokio::test]
async fn a_conflict_on_a_row_change_reads_again_and_writes_nothing() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;
    rules.changed_elsewhere(vec![rule("news"), rule("bank")]);

    act(
        &app,
        RulesIntent::Delete {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;

    assert_eq!(rules.held().writes.len(), 0);
    let page = app.rules_page();
    assert_eq!(page.rules.len(), 2);
    assert_eq!(
        page.outcome.unwrap().result,
        RulesResult::ChangedElsewhere {
            edited: RuleElsewhere::Untouched
        }
    );
}

#[tokio::test]
async fn a_removed_account_is_forgotten() {
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    app.remove_account(&engine_api::AccountId::try_from("sieve").unwrap())
        .await;

    let page = app.rules_page();
    assert_eq!(page.accounts.len(), 1);
    assert_eq!(
        page.selected.as_deref(),
        Some("plain"),
        "another shown at once"
    );
    assert_eq!(page.rules, []);
}

#[tokio::test]
async fn a_rules_service_that_turns_out_not_to_be_there_offers_no_rules() {
    // A ManageSieve service still being looked for answers its first call this way when it is
    // not there.
    let rules = FakeRules::new(vec![rule("news")], sieve_vocabulary());
    rules
        .held()
        .read_failures
        .push_back(ProviderError::item_unavailable("no ManageSieve here"));
    let (app, _) = fixture(&rules);

    act(&app, RulesIntent::Opened).await;

    assert_eq!(app.rules_page().state, RulesListState::NotOffered);
    assert_eq!(app.rules_page().accounts[1].offer, RulesOffer::NotOffered);
}

#[tokio::test]
async fn a_folder_the_account_does_not_list_is_named_by_the_rule_s_own_path() {
    let path = engine_api::MailboxPath::new("Lists/Rust").unwrap();
    let filing = MailRule::typed(
        Match::default(),
        vec![Action::FileInto {
            mailbox: engine_api::RuleMailbox::Path(path),
            copy: false,
        }],
    );
    let rules = FakeRules::new(vec![filing], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    let page = app.rules_page();
    let action = &page.rules[0].summary.as_ref().unwrap().actions[0];
    assert_eq!(
        action.kind,
        Some(mailcal_rules::mail_rules::RuleActionKind::MoveToFolder)
    );
    assert_eq!(action.folder, None);
    assert_eq!(action.folder_path.as_deref(), Some("Lists/Rust"));
    assert!(
        action.takes_folder,
        "decided in the core, so a client need not match kinds"
    );
}

#[tokio::test]
async fn a_size_is_given_as_a_number_and_a_unit_as_well_as_text() {
    let larger = MailRule::typed(
        Match::all(vec![Condition::Size(engine_api::SizeBound::Over(2048))]),
        vec![Action::Discard],
    );
    let rules = FakeRules::new(vec![larger], sieve_vocabulary());
    let (app, _) = fixture(&rules);
    act(&app, RulesIntent::Opened).await;

    let page = app.rules_page();
    let condition = &page.rules[0].summary.as_ref().unwrap().conditions[0];
    assert_eq!(condition.kind, Some(RuleConditionKind::LargerThan));
    assert_eq!(condition.values, ["2"]);
    assert_eq!(condition.size_amount, Some(2));
    assert_eq!(condition.size_unit, Some(RuleSizeUnit::Kb));
    act(&app, RulesIntent::Edit { rule: id(&page, 0) }).await;
    assert_eq!(
        app.rule_editor().unwrap().conditions[0].size_amount,
        Some(2)
    );
    assert!(!app.rule_editor().unwrap().actions[0].takes_folder);
}
