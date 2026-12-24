//! Folder actions, named the way the engine says the account names a folder in a rule: the
//! editor's folder list, a save that files into a folder, the folder a read rule names by path or
//! by role, and one the account no longer has.

use std::sync::{Arc, Mutex};

use engine_api::{
    Action, MailRule, MailboxId, MailboxPath, MailboxRole, Match, RuleFeature, RuleMailbox, Support,
};
use mailcal_rules::{
    FolderRole,
    mail_rules::{RuleActionKind, RuleActionSummary},
};

use super::{
    super::RuleEditorChange,
    RulesIntent, act,
    editor::{change, set_value},
    id,
};
use crate::{
    App, Intent,
    tests_fakes::{FakeProvider, FakeRules, account, app, sieve_vocabulary},
};

/// A JMAP-shaped account (folders named by id, roles by role) with an Inbox and the folders
/// `Receipts` and `Lists`, its folder list synced, holding `rules`.
async fn filing(rules: Vec<MailRule>) -> (App<FakeProvider>, Arc<FakeRules>) {
    let vocabulary = sieve_vocabulary().with(RuleFeature::FileIntoId, Support::Exact);
    let held = FakeRules::new(rules, vocabulary);
    let provider =
        FakeProvider::imap_inbox(Vec::new(), &["Receipts", "Lists"]).with_rules(Arc::clone(&held));
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("sieve", provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    act(&app, RulesIntent::Opened).await;
    (app, held)
}

fn filing_into(mailbox: RuleMailbox) -> MailRule {
    MailRule::typed(
        Match::default(),
        vec![Action::FileInto {
            mailbox,
            copy: false,
        }],
    )
}

fn action(app: &App<FakeProvider>, index: usize) -> RuleActionSummary {
    app.rules_page().rules[index]
        .summary
        .as_ref()
        .unwrap()
        .actions[0]
        .clone()
}

#[tokio::test]
async fn the_editor_offers_the_folders_a_rule_can_file_into_and_a_save_files_into_one() {
    let (app, held) = filing(Vec::new()).await;
    act(&app, RulesIntent::New).await;

    let editor = app.rule_editor().unwrap();
    let keys: Vec<_> = editor.folders.iter().map(|f| f.key.as_str()).collect();
    assert!(
        keys.contains(&"Receipts") && keys.contains(&"Lists"),
        "{keys:?}"
    );
    assert!(editor.action_kinds.contains(&RuleActionKind::MoveToFolder));

    act(&app, set_value(0, "shop@example.org")).await;
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::MoveToFolder,
        }),
    )
    .await;
    assert!(app.rule_editor().unwrap().actions[0].needs_folder);
    act(
        &app,
        change(RuleEditorChange::SetFolder {
            row: 0,
            folder: "Receipts".to_owned(),
        }),
    )
    .await;
    assert!(app.rule_editor().unwrap().can_save);
    act(&app, RulesIntent::Save).await;

    let written = held.held().writes[0][0].clone();
    let RuleMailbox::Id(id) = written_into(&written) else {
        panic!("a JMAP account names a folder by its id");
    };
    assert_eq!(id.as_str(), "Receipts");
    let shown = action(&app, 0);
    assert_eq!(
        shown.folder.map(|folder| folder.name),
        Some("Receipts".to_owned())
    );
}

fn written_into(rule: &MailRule) -> RuleMailbox {
    let engine_api::RuleBody::Typed(typed) = &rule.body else {
        panic!("typed");
    };
    let Action::FileInto { mailbox, .. } = &typed.actions[0] else {
        panic!("files into a folder");
    };
    mailbox.clone()
}

#[tokio::test]
async fn a_read_rule_s_folder_is_named_by_path_by_role_or_as_one_the_account_no_longer_has() {
    let lists = MailboxPath::new("Lists").unwrap();
    let gone = MailboxId::try_from("Gone").unwrap();
    let (app, _) = filing(vec![
        filing_into(RuleMailbox::Path(lists)),
        filing_into(RuleMailbox::Role(MailboxRole::Inbox)),
        filing_into(RuleMailbox::Role(MailboxRole::Archive)),
        filing_into(RuleMailbox::Id(gone)),
    ])
    .await;

    // A path where the account's folder ids are not paths names no folder, and shows as written.
    let by_path = action(&app, 0);
    assert_eq!(by_path.folder, None);
    assert_eq!(by_path.folder_path.as_deref(), Some("Lists"));
    let by_role = action(&app, 1);
    let inbox = by_role.folder.expect("the one folder with the role");
    assert_eq!(inbox.role, Some(FolderRole::Inbox));
    let unheld = action(&app, 2);
    assert_eq!(unheld.folder, None);
    assert_eq!(
        unheld.folder_role,
        Some(FolderRole::Archive),
        "the role, named as such"
    );
    let gone = action(&app, 3);
    assert!(gone.takes_folder);
    assert_eq!(
        (gone.folder, gone.folder_path, gone.folder_role),
        (None, None, None)
    );

    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 3),
        },
    )
    .await;
    let editor = app.rule_editor().unwrap();
    assert!(
        !editor.actions[0].needs_folder,
        "untouched, it stays as it is"
    );
    assert!(editor.can_save);
}

#[tokio::test]
async fn a_rule_filing_into_all_mail_names_it_and_a_role_no_client_can_name_is_none() {
    let vocabulary = sieve_vocabulary().with(RuleFeature::FileIntoId, Support::Exact);
    let held = FakeRules::new(
        vec![
            filing_into(RuleMailbox::Id(MailboxId::try_from("ALL_MAIL").unwrap())),
            filing_into(RuleMailbox::Role(MailboxRole::Flagged)),
        ],
        vocabulary,
    );
    let provider = FakeProvider::with_all_mail(Vec::new()).with_rules(held);
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("jmap", provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    act(&app, RulesIntent::Opened).await;

    // The pane leaves all mail out; a rule filing into it still names it.
    let all = action(&app, 0);
    assert_eq!(
        all.folder.map(|folder| folder.name),
        Some("All Mail".to_owned())
    );
    let flagged = action(&app, 1);
    assert_eq!((flagged.folder, flagged.folder_role), (None, None));

    // In the editor, a folder it does not offer is named, not given as a key it cannot show.
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    let editor = app.rule_editor().unwrap();
    let row = &editor.actions[0];
    assert_eq!(row.folder, None);
    assert_eq!(row.folder_name.as_deref(), Some("All Mail"));
    assert!(!row.needs_folder && editor.can_save);
    assert!(editor.folders.iter().all(|folder| folder.key != "ALL_MAIL"));
}

#[tokio::test]
async fn a_summary_names_a_nested_folder_with_the_folders_it_sits_inside() {
    let vocabulary = sieve_vocabulary().with(RuleFeature::FileIntoId, Support::Exact);
    let held = FakeRules::new(
        vec![filing_into(RuleMailbox::Id(
            MailboxId::try_from("2025").unwrap(),
        ))],
        vocabulary,
    );
    let provider = FakeProvider::imap_inbox(Vec::new(), &["Archive", "2025"])
        .filing_under("2025", "Archive")
        .with_rules(Arc::clone(&held));
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("sieve", provider)], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    act(&app, RulesIntent::Opened).await;

    let folder = action(&app, 0).folder.unwrap();
    assert_eq!(
        (folder.name.as_str(), folder.path.as_str()),
        ("2025", "Archive / 2025")
    );
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;
    let editor = app.rule_editor().unwrap();
    let offered = editor.folders.iter().find(|f| f.key == "2025").unwrap();
    assert_eq!(
        (offered.depth, offered.path.as_str()),
        (1, "Archive / 2025")
    );
}

#[tokio::test]
async fn a_new_rule_does_not_say_what_it_lacks_until_touched_or_a_held_save() {
    let (app, held) = filing(Vec::new()).await;
    act(&app, RulesIntent::New).await;
    let editor = app.rule_editor().unwrap();
    assert_eq!(editor.actions[0].kind, RuleActionKind::MoveToFolder);
    assert!(!editor.actions[0].needs_folder && !editor.can_save);
    assert!(
        !editor.actions[0].folder_gone,
        "no folder chosen yet, none gone"
    );

    act(&app, RulesIntent::Save).await;
    assert!(
        app.rule_editor().unwrap().actions[0].needs_folder,
        "a held Save says it"
    );
    act(&app, RulesIntent::Cancel).await;

    act(&app, RulesIntent::New).await;
    act(&app, change(RuleEditorChange::RemoveAction { row: 0 })).await;
    assert!(
        app.rule_editor().unwrap().no_action,
        "the last action removed"
    );
    act(&app, change(RuleEditorChange::AddAction)).await;
    let editor = app.rule_editor().unwrap();
    assert!(!editor.no_action && !editor.actions[0].needs_folder);
    act(
        &app,
        change(RuleEditorChange::SetActionKind {
            row: 0,
            kind: RuleActionKind::MoveToFolder,
        }),
    )
    .await;
    assert!(
        app.rule_editor().unwrap().actions[0].needs_folder,
        "a kind chosen"
    );
    assert_eq!(held.held().writes.len(), 0);
}

#[tokio::test]
async fn an_editor_row_naming_a_folder_the_account_no_longer_has_says_so() {
    let gone = MailboxId::try_from("Gone").unwrap();
    let (app, _) = filing(vec![filing_into(RuleMailbox::Id(gone))]).await;
    act(
        &app,
        RulesIntent::Edit {
            rule: id(&app.rules_page(), 0),
        },
    )
    .await;

    let editor = app.rule_editor().unwrap();
    let row = &editor.actions[0];
    assert!(row.folder_gone && !row.needs_folder);
    assert_eq!(
        (
            row.folder.as_ref(),
            row.folder_name.as_ref(),
            row.folder_path.as_ref()
        ),
        (None, None, None)
    );
}
