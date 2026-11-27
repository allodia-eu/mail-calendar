//! What Settings → Rules draws from the core's page, and what each control asks for.
//!
//! Asserted on the rendered widgets and called from the crate's single `gtk::init` test (see
//! [`crate::ui::mailbox::tests`]).

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    ControlState, RuleActionKind, RuleActionSummary, RuleRow, RuleSummary, RulesAccount,
    RulesChangeKind, RulesFailure, RulesIntent, RulesListState, RulesOffer, RulesOutcome,
    RulesPage, RulesResult,
};

use super::{Actions, page_content, words};
use crate::{
    l10n,
    ui::{
        controls::tests::spins,
        mailbox::tests::{every_row_belongs_to_a_list, rendered_labels},
    },
};

pub(crate) fn all() {
    the_picker_lists_every_account_and_a_pick_selects_it();
    each_state_of_the_selected_account_is_drawn();
    a_rule_draws_exactly_the_controls_it_offers_and_each_reaches_its_intent();
    a_rule_made_elsewhere_in_error_and_off_says_so();
    the_last_outcome_is_said_on_the_page();
    super::editor::tests::all();
}

pub(super) const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};
pub(super) const HELD: ControlState = ControlState {
    enabled: false,
    running: false,
};
pub(super) const RUNNING: ControlState = ControlState {
    enabled: false,
    running: true,
};

/// What the page's controls asked for, in order.
type Asked = Rc<RefCell<Vec<String>>>;

fn actions(asked: &Asked) -> Actions {
    let (send, delete) = (asked.clone(), asked.clone());
    Actions {
        send: Rc::new(move |intent: RulesIntent| send.borrow_mut().push(format!("{intent:?}"))),
        delete: Rc::new(move |rule| delete.borrow_mut().push(format!("ask delete {rule}"))),
    }
}

fn account(id: &str, offer: RulesOffer) -> RulesAccount {
    RulesAccount {
        account_id: id.to_owned(),
        email: format!("{id}@test.local"),
        offer,
    }
}

fn page(state: RulesListState) -> RulesPage {
    RulesPage {
        accounts: vec![
            account("ada", RulesOffer::Offered),
            account("grace", RulesOffer::NotOffered),
        ],
        selected: Some("ada".to_owned()),
        picker: FREE,
        state,
        rules: Vec::new(),
        inactive: false,
        add: Some(FREE),
        refresh: FREE,
        outcome: None,
        editor_open: false,
    }
}

fn rule(id: &str) -> RuleRow {
    RuleRow {
        id: id.to_owned(),
        name: Some(format!("Rule {id}")),
        summary: Some(RuleSummary {
            match_any: false,
            conditions: Vec::new(),
            exceptions: Vec::new(),
            actions: vec![RuleActionSummary {
                kind: Some(RuleActionKind::MarkRead),
                folder: None,
                folder_path: None,
                addresses: Vec::new(),
            }],
            stop: false,
        }),
        enabled: true,
        in_error: false,
        made_elsewhere: false,
        read_only: false,
        toggle: None,
        edit: None,
        move_up: None,
        move_down: None,
        delete: None,
    }
}

fn drawn(page: &RulesPage) -> (gtk::Box, Asked) {
    let asked = Asked::default();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page_content(&body, page, &actions(&asked));
    every_row_belongs_to_a_list(body.upcast_ref());
    (body, asked)
}

/// The control named `name`, the name a redraw restores the focus by.
pub(super) fn named<T: IsA<gtk::Widget>>(root: &gtk::Box, name: &str) -> Option<T> {
    super::named(root.upcast_ref(), name).and_then(|widget| widget.downcast().ok())
}

fn shows(root: &gtk::Box, text: &str) -> bool {
    rendered_labels(root.upcast_ref())
        .iter()
        .any(|shown| shown.contains(text))
}

fn the_picker_lists_every_account_and_a_pick_selects_it() {
    let (body, asked) = drawn(&page(RulesListState::Listed));
    let picker = named::<adw::ComboRow>(&body, "rules-account").expect("the picker");
    let labels = picker
        .model()
        .and_downcast::<gtk::StringList>()
        .expect("strings");
    assert_eq!(labels.string(0).as_deref(), Some("ada@test.local"));
    assert_eq!(
        labels.string(1).map(|label| label.to_string()),
        Some(format!(
            "grace@test.local · {}",
            l10n::rules_offer_not_offered()
        ))
    );
    assert_eq!(picker.selected(), 0);
    assert!(asked.borrow().is_empty(), "drawing asked for nothing");
    picker.set_selected(1);
    assert_eq!(
        *asked.borrow(),
        [format!(
            "{:?}",
            RulesIntent::SelectAccount {
                account: "grace".to_owned()
            }
        )]
    );

    let mut held = page(RulesListState::Listed);
    held.picker = HELD;
    let (body, _) = drawn(&held);
    assert!(
        !named::<adw::ComboRow>(&body, "rules-account")
            .expect("picker")
            .is_sensitive()
    );

    let mut none = page(RulesListState::Listed);
    none.accounts.clear();
    none.selected = None;
    let (body, _) = drawn(&none);
    assert!(shows(&body, l10n::settings_accounts_empty()));
    assert!(named::<adw::ComboRow>(&body, "rules-account").is_none());
}

fn each_state_of_the_selected_account_is_drawn() {
    let (body, _) = drawn(&page(RulesListState::Loading));
    assert!(shows(&body, l10n::rules_loading()) && spins(&body));
    assert!(
        named::<gtk::Button>(&body, "rules-new").is_none(),
        "nothing to add to yet"
    );

    for (state, said) in [
        (RulesListState::NotConnected, l10n::rules_not_connected()),
        (RulesListState::NotOffered, l10n::rules_not_offered()),
    ] {
        let (body, _) = drawn(&page(state));
        assert!(shows(&body, said));
        assert!(named::<gtk::Button>(&body, "rules-new").is_none());
        assert!(named::<gtk::Button>(&body, "rules-refresh").is_none());
    }

    let failed = RulesListState::Failed {
        failure: RulesFailure::SignIn,
    };
    let (body, asked) = drawn(&page(failed));
    assert!(shows(&body, l10n::rules_read_failed()));
    assert!(shows(&body, l10n::rules_failure_sign_in()));
    let again = named::<gtk::Button>(&body, "rules-try-again").expect("Try again");
    again.emit_clicked();
    assert_eq!(*asked.borrow(), [format!("{:?}", RulesIntent::Refresh)]);
    let mut reading = page(failed);
    reading.refresh = RUNNING;
    let (body, _) = drawn(&reading);
    let again = named::<gtk::Button>(&body, "rules-try-again").expect("Try again");
    assert!(spins(&again) && !again.is_sensitive());

    let mut empty = page(RulesListState::Listed);
    empty.inactive = true;
    let (body, asked) = drawn(&empty);
    assert!(shows(&body, l10n::rules_empty()));
    assert!(shows(&body, l10n::rules_inactive()));
    named::<gtk::Button>(&body, "rules-new")
        .expect("New rule")
        .emit_clicked();
    named::<gtk::Button>(&body, "rules-refresh")
        .expect("Refresh")
        .emit_clicked();
    assert_eq!(
        *asked.borrow(),
        [
            format!("{:?}", RulesIntent::New),
            format!("{:?}", RulesIntent::Refresh)
        ]
    );
    let mut no_add = page(RulesListState::Listed);
    no_add.add = None;
    let (body, _) = drawn(&no_add);
    assert!(
        named::<gtk::Button>(&body, "rules-new").is_none(),
        "None is not drawn"
    );
}

fn a_rule_draws_exactly_the_controls_it_offers_and_each_reaches_its_intent() {
    let mut listed = page(RulesListState::Listed);
    let offers_all = RuleRow {
        toggle: Some(FREE),
        edit: Some(FREE),
        move_up: Some(HELD),
        move_down: Some(FREE),
        delete: Some(FREE),
        ..rule("r1")
    };
    let running = RuleRow {
        toggle: Some(RUNNING),
        delete: Some(HELD),
        ..rule("r2")
    };
    listed.rules = vec![offers_all, running, rule("r3")];
    let (body, asked) = drawn(&listed);
    assert!(shows(&body, "Rule r1") && shows(&body, "Rule r3"));
    assert!(shows(
        &body,
        &words::summary(listed.rules[0].summary.as_ref().expect("summary"))[1]
    ));

    let toggle = named::<gtk::Button>(&body, "rule-0-toggle").expect("switch");
    assert!(rendered_labels(toggle.upcast_ref()).contains(&l10n::rules_turn_off().to_owned()));
    let up = named::<gtk::Button>(&body, "rule-0-up").expect("move up");
    assert!(!up.is_sensitive(), "held on the first rule");
    toggle.emit_clicked();
    named::<gtk::Button>(&body, "rule-0-edit")
        .expect("edit")
        .emit_clicked();
    named::<gtk::Button>(&body, "rule-0-down")
        .expect("move down")
        .emit_clicked();
    named::<gtk::Button>(&body, "rule-0-delete")
        .expect("delete")
        .emit_clicked();
    let id = || "r1".to_owned();
    assert_eq!(
        *asked.borrow(),
        [
            format!("{:?}", RulesIntent::Toggle { rule: id() }),
            format!("{:?}", RulesIntent::Edit { rule: id() }),
            format!("{:?}", RulesIntent::MoveDown { rule: id() }),
            "ask delete r1".to_owned(),
        ],
        "a deletion is asked before it is sent"
    );

    let switching = named::<gtk::Button>(&body, "rule-1-toggle").expect("switch");
    assert!(spins(&switching) && !switching.is_sensitive());
    assert!(named::<gtk::Button>(&body, "rule-1-edit").is_none());
    assert!(named::<gtk::Button>(&body, "rule-1-up").is_none());
    for control in ["toggle", "edit", "up", "down", "delete"] {
        assert!(
            named::<gtk::Button>(&body, &format!("rule-2-{control}")).is_none(),
            "a rule offering no {control} draws none"
        );
    }
}

fn a_rule_made_elsewhere_in_error_and_off_says_so() {
    let mut listed = page(RulesListState::Listed);
    listed.rules = vec![RuleRow {
        name: None,
        summary: None,
        enabled: false,
        in_error: true,
        made_elsewhere: true,
        read_only: true,
        toggle: Some(FREE),
        ..rule("r1")
    }];
    let (body, _) = drawn(&listed);
    for said in [
        l10n::rules_unnamed(),
        l10n::rules_made_elsewhere(),
        l10n::rules_in_error(),
        l10n::rules_read_only(),
        l10n::rules_off(),
    ] {
        assert!(shows(&body, said), "{said:?} is said");
    }
    let toggle = named::<gtk::Button>(&body, "rule-0-toggle").expect("switch");
    assert!(rendered_labels(toggle.upcast_ref()).contains(&l10n::rules_turn_on().to_owned()));
}

fn the_last_outcome_is_said_on_the_page() {
    let mut saved = page(RulesListState::Listed);
    saved.outcome = Some(RulesOutcome {
        serial: 3,
        change: RulesChangeKind::Delete,
        result: RulesResult::Refused {
            failure: RulesFailure::Unreachable,
        },
    });
    let (body, _) = drawn(&saved);
    assert!(shows(&body, l10n::rules_outcome_not_saved()));
    assert!(shows(&body, l10n::rules_failure_unreachable()));
}
