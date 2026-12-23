//! Settings → Rules as it is put together: free while nothing runs; while the editor is open or a
//! change is written every control held and the one that started it running; a control the rule
//! does not offer absent; and the page reached from a host.

use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use mailcal_rules::mail_rules as vm;

use super::convert::{editor, page};
use crate::{
    ControlState, Intent, LogLevel, MailcalApp, RuleConditionKind, RulesIntent, RulesListState,
    Surface,
    tests::{ChannelObserver, NullLogger, RecordingCredentialStore, RecordingStoreHandle},
};

const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};
const HELD: ControlState = ControlState {
    enabled: false,
    running: false,
};
const RUNNING: ControlState = ControlState {
    enabled: false,
    running: true,
};

fn row(id: &str, first: bool, last: bool) -> vm::RuleRowView {
    vm::RuleRowView {
        id: id.to_owned(),
        key: id.to_owned(),
        name: Some(id.to_owned()),
        summary: None,
        enabled: true,
        in_error: false,
        made_elsewhere: false,
        read_only: false,
        can_edit: true,
        can_toggle: true,
        can_reorder: true,
        can_delete: true,
        first,
        last,
    }
}

fn view(work: Option<vm::RulesWork>, editor_open: bool) -> vm::RulesView {
    vm::RulesView {
        accounts: vec![vm::RulesAccountRow {
            account_id: "acct".to_owned(),
            email: "me@example.org".to_owned(),
            offer: vm::RulesOffer::Offered,
        }],
        selected: Some("acct".to_owned()),
        state: vm::RulesListState::Listed,
        rules: vec![row("1.0", true, false), row("1.1", false, true)],
        inactive: false,
        can_add: true,
        held: work.is_some() || editor_open,
        picker_held: matches!(work, Some(vm::RulesWork::Writing { .. })) || editor_open,
        work,
        outcome: None,
        editor_open,
        focus_after_editor: None,
        focus_pending: false,
    }
}

#[test]
fn every_control_is_free_while_nothing_runs_and_the_ends_cannot_move_past_themselves() {
    let page = page(view(None, false), None);
    let first = &page.rules[0];
    assert_eq!(first.toggle, Some(FREE));
    assert_eq!(first.edit, Some(FREE));
    assert_eq!(first.move_up, Some(HELD), "the first rule cannot move up");
    assert_eq!(first.move_down, Some(FREE));
    assert_eq!(page.rules[1].move_down, Some(HELD));
    assert_eq!(page.add, Some(FREE));
    assert_eq!(page.refresh, FREE);
    assert_eq!(page.picker, FREE);
}

#[test]
fn while_a_change_is_written_every_control_is_held_and_its_own_runs() {
    let work = vm::RulesWork::Writing {
        change: vm::RulesChangeKind::Delete,
        rule: Some("1.1".to_owned()),
    };
    let page = page(view(Some(work), false), None);
    assert_eq!(page.rules[1].delete, Some(RUNNING));
    assert_eq!(page.rules[0].delete, Some(HELD));
    assert_eq!(page.rules[1].toggle, Some(HELD));
    assert_eq!(page.add, Some(HELD));
    assert_eq!(page.refresh, HELD);
    assert_eq!(page.picker, HELD);
}

#[test]
fn a_read_runs_the_refresh_and_leaves_the_picker_free() {
    let page = page(view(Some(vm::RulesWork::Reading), false), None);
    assert_eq!(page.refresh, RUNNING);
    assert_eq!(page.picker, FREE);
    assert_eq!(page.rules[0].edit, Some(HELD));
}

#[test]
fn the_open_editor_holds_the_page_and_a_rule_offers_only_its_own_controls() {
    let mut view = view(None, true);
    view.rules[0].can_toggle = false;
    view.rules[0].can_edit = false;
    view.rules[1].can_reorder = false;
    let page = page(view, None);
    assert_eq!(page.rules[0].toggle, None);
    assert_eq!(page.rules[0].edit, None);
    assert_eq!(page.rules[0].delete, Some(HELD));
    assert_eq!(page.rules[1].move_up, None);
    assert_eq!(page.add, Some(HELD));
}

#[test]
fn the_editor_holds_its_fields_while_it_saves_and_runs_save() {
    let open = vm::RuleEditorView {
        account_id: "acct".to_owned(),
        is_new: true,
        name: Some(String::new()),
        name_refusal: None,
        enabled: Some(true),
        stop: None,
        stop_expert: false,
        match_any: Some(false),
        conditions: vec![vm::RuleConditionRowView {
            kind: vm::RuleConditionKind::From,
            operator: Some(vm::RuleTextOperator::Contains),
            operators: vec![vm::RuleTextOperator::Contains, vm::RuleTextOperator::Is],
            header: None,
            values: vec![vm::RuleValueView {
                text: String::new(),
                refusal: Some(vm::RuleValueRefusal::Empty),
            }],
            size_unit: None,
            size_amount: None,
            can_add_value: true,
            can_remove_value: false,
        }],
        exceptions: None,
        actions: Vec::new(),
        condition_kinds: vec![vm::RuleConditionKind::From],
        exception_kinds: Vec::new(),
        action_kinds: vec![vm::RuleActionKind::MarkRead],
        expert_condition_kinds: Vec::new(),
        expert_action_kinds: Vec::new(),
        preview: vm::RuleSummary {
            match_any: false,
            conditions: Vec::new(),
            exceptions: Vec::new(),
            actions: Vec::new(),
            stop: false,
        },
        save_asks: None,
        labels: Vec::new(),
        folders: Vec::new(),
        problems: Vec::new(),
        no_action: true,
        can_add_condition: true,
        can_add_exception: false,
        can_add_action: true,
        closing: false,
        can_save: false,
        saving: false,
        read_failure: None,
        outcome: None,
    };
    let idle = editor(open.clone());
    assert_eq!(idle.save, HELD);
    assert_eq!(idle.fields, FREE);
    assert_eq!(idle.cancel, FREE);
    assert_eq!(idle.add_condition, Some(FREE));
    assert_eq!(idle.conditions[0].kind, RuleConditionKind::From);

    let saving = editor(vm::RuleEditorView {
        can_save: true,
        saving: true,
        ..open
    });
    assert_eq!(saving.save, RUNNING);
    assert_eq!(saving.fields, HELD);
    assert_eq!(
        saving.cancel, FREE,
        "a window closed meanwhile leaves no editor behind"
    );
    assert_eq!(saving.add_condition, Some(HELD));
    assert_eq!(
        saving.add_exception, None,
        "the account offers no kind for one"
    );
}

#[test]
fn a_host_reaches_the_page_and_its_opening_signals_it() {
    let (tx, rx) = mpsc::channel();
    let dir = crate::tests::temp_data_dir("rules-page");
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        Vec::new(),
        dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(RecordingStoreHandle(Arc::new(
            RecordingCredentialStore::default(),
        ))),
    )
    .expect("the app boots");

    app.rules_page_opened();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !rx
        .try_iter()
        .any(|surface| matches!(surface, Surface::Rules))
    {
        assert!(Instant::now() < deadline, "the page was never signalled");
        std::thread::sleep(Duration::from_millis(5));
    }
    app.dispatch(Intent::Rules {
        intent: RulesIntent::SelectAccount {
            account: "nobody".to_owned(),
        },
    });

    let page = app.rules_page();
    assert_eq!(page.accounts, []);
    assert_eq!(page.selected, None);
    assert_eq!(page.state, RulesListState::NoAccounts);
    assert_eq!(app.rule_editor(), None);

    // A rule made from a message of an account that offers nothing opens no editor.
    assert!(!app.rules_offered("nobody".to_owned()));
    app.dispatch(Intent::Rules {
        intent: RulesIntent::NewFromMessage {
            account: "nobody".to_owned(),
            key: "m1".to_owned(),
        },
    });
    assert_eq!(app.rule_editor(), None);
}
