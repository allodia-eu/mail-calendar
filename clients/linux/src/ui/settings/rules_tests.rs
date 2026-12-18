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

use super::{
    page::{self, Actions},
    words,
};
use crate::{
    l10n,
    ui::{
        controls::{self, tests::spins},
        mailbox::tests::{every_row_belongs_to_a_list, rendered_labels},
    },
};

pub(crate) fn all() {
    the_picker_lists_every_account_and_a_pick_selects_it();
    each_state_of_the_selected_account_is_drawn();
    a_rule_draws_exactly_the_controls_it_offers_and_each_reaches_its_intent();
    a_rule_made_elsewhere_in_error_and_off_says_so();
    the_last_outcome_is_said_on_the_page();
    quick_work_draws_held_only_what_it_held();
    super::focus_tests::all();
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
pub(super) type Asked = Rc<RefCell<Vec<String>>>;

pub(super) fn actions(asked: &Asked, waiting: Option<&'static str>) -> Actions {
    let (send, delete, sign_in) = (asked.clone(), asked.clone(), asked.clone());
    Actions {
        send: Rc::new(move |intent: RulesIntent| send.borrow_mut().push(format!("{intent:?}"))),
        delete: Rc::new(move |rule, name: Option<String>| {
            delete
                .borrow_mut()
                .push(format!("ask delete {rule} {name:?}"));
        }),
        sign_in: Rc::new(move |account| sign_in.borrow_mut().push(format!("sign in {account}"))),
        waiting: Rc::new(move || {
            waiting.map(|title| {
                let row = adw::ActionRow::new();
                row.set_title(title);
                row
            })
        }),
    }
}

fn account(id: &str, offer: RulesOffer) -> RulesAccount {
    RulesAccount {
        account_id: id.to_owned(),
        email: format!("{id}@test.local"),
        offer,
    }
}

pub(super) fn page(state: RulesListState) -> RulesPage {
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
        remedy: None,
        outcome: None,
        focus_after_editor: None,
        focus_pending: false,
        editor_open: false,
    }
}

pub(super) fn rule(id: &str) -> RuleRow {
    RuleRow {
        id: format!("listing-{id}"),
        key: id.to_owned(),
        name: Some(format!("Rule {id}")),
        summary: Some(RuleSummary {
            match_any: false,
            conditions: Vec::new(),
            exceptions: Vec::new(),
            actions: vec![RuleActionSummary {
                kind: Some(RuleActionKind::MarkRead),
                takes_folder: false,
                folder: None,
                folder_path: None,
                folder_role: None,
                addresses: Vec::new(),
                labels: Vec::new(),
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

pub(super) fn drawn_with(page: &RulesPage, waiting: Option<&'static str>) -> (gtk::Box, Asked) {
    let asked = Asked::default();
    let actions = actions(&asked, waiting);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page::picker(&body, page, &actions);
    page::outcome(&body, page.outcome.as_ref());
    page::list(&body, page, &page::keys(&page.rules), &actions);
    every_row_belongs_to_a_list(body.upcast_ref());
    (body, asked)
}

pub(super) fn drawn(page: &RulesPage) -> (gtk::Box, Asked) {
    drawn_with(page, None)
}

pub(super) fn descendants<T: IsA<gtk::Widget>>(root: &gtk::Widget) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(wanted) = widget.downcast_ref::<T>() {
            found.push(wanted.clone());
        }
        found.extend(descendants::<T>(&widget));
        child = widget.next_sibling();
    }
    found
}

/// The control named `name`, the name a redraw restores the focus by.
pub(super) fn named<T: IsA<gtk::Widget>>(root: &gtk::Box, name: &str) -> Option<T> {
    super::focus::named(root.upcast_ref(), name).and_then(|widget| widget.downcast().ok())
}

pub(super) fn shows(root: &gtk::Box, text: &str) -> bool {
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

    let mut none = page(RulesListState::NoAccounts);
    none.accounts.clear();
    none.selected = None;
    let (body, _) = drawn(&none);
    assert!(shows(&body, l10n::rules_no_accounts()));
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
        assert!(
            named::<gtk::Button>(&body, "rules-refresh").is_some(),
            "Refresh is the picker's, drawn as the record says"
        );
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
    let refresh = named::<gtk::Button>(&body, "rules-refresh").expect("Refresh");
    assert!(
        refresh.ancestor(adw::ComboRow::static_type()).is_some(),
        "Refresh sits on the Account row"
    );
    assert!(
        descendants::<adw::PreferencesGroup>(body.upcast_ref())
            .iter()
            .all(|group| group.title().is_empty()),
        "no group repeats the address the picker shows"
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
    let keys = page::keys(&listed.rules);
    let at = |index: usize, control: &str| format!("rule-{}-{control}", keys[index]);
    assert!(shows(&body, "Rule r1") && shows(&body, "Rule r3"));
    assert!(shows(
        &body,
        &words::summary(listed.rules[0].summary.as_ref().expect("summary"))[1]
    ));

    let toggle = named::<gtk::Switch>(&body, &at(0, "toggle")).expect("switch");
    assert!(toggle.is_active(), "on as the rule runs");
    let up = named::<gtk::Button>(&body, &at(0, "up")).expect("move up");
    assert!(!up.is_sensitive(), "held on the first rule");
    toggle.set_active(false);
    assert!(!toggle.is_active(), "it moves when pressed");
    named::<gtk::Button>(&body, &at(0, "edit"))
        .expect("edit")
        .emit_clicked();
    named::<gtk::Button>(&body, &at(0, "down"))
        .expect("move down")
        .emit_clicked();
    named::<gtk::Button>(&body, &at(0, "delete"))
        .expect("delete")
        .emit_clicked();
    let id = || "listing-r1".to_owned();
    assert_eq!(
        *asked.borrow(),
        [
            format!("{:?}", RulesIntent::Toggle { rule: id() }),
            format!("{:?}", RulesIntent::Edit { rule: id() }),
            format!("{:?}", RulesIntent::MoveDown { rule: id() }),
            "ask delete listing-r1 Some(\"Rule r1\")".to_owned(),
        ],
        "a deletion is asked before it is sent"
    );

    let switching = named::<gtk::Switch>(&body, &at(1, "toggle")).expect("switch");
    assert!(!switching.is_sensitive());
    assert!(
        switching.parent().is_some_and(|line| spins(&line)),
        "its spinner beside it"
    );
    assert!(named::<gtk::Button>(&body, &at(1, "edit")).is_none());
    assert!(named::<gtk::Button>(&body, &at(1, "up")).is_none());
    for control in ["toggle", "edit", "up", "down", "delete"] {
        assert!(
            named::<gtk::Button>(&body, &at(2, control)).is_none(),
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
    let key = &page::keys(&listed.rules)[0];
    for said in [
        l10n::rules_unnamed(),
        l10n::rules_made_elsewhere(),
        l10n::rules_in_error(),
        l10n::rules_read_only(),
    ] {
        assert!(shows(&body, said), "{said:?} is said");
    }
    let toggle = named::<gtk::Switch>(&body, &format!("rule-{key}-toggle")).expect("switch");
    assert!(!toggle.is_active());
    assert!(
        !shows(&body, l10n::rules_off()),
        "the switch says it is off"
    );

    // Without a switch, a mark beside the controls says so; a rule without a name is titled by
    // what it does.
    listed.rules = vec![RuleRow {
        name: None,
        enabled: false,
        ..rule("r2")
    }];
    let (body, _) = drawn(&listed);
    assert!(shows(&body, l10n::rules_off()));
    let summary = listed.rules[0].summary.as_ref().expect("summary");
    let title = l10n::rules_title_unnamed(
        l10n::rules_summary_every_message(),
        &words::action(&summary.actions[0]),
    );
    assert!(shows(&body, &title), "{title:?} titles it");
}

fn the_last_outcome_is_said_on_the_page() {
    let mut saved = page(RulesListState::Listed);
    saved.outcome = Some(RulesOutcome {
        serial: 3,
        transient: false,
        change: RulesChangeKind::Delete,
        result: RulesResult::Refused {
            failure: RulesFailure::Unreachable,
        },
    });
    let (body, _) = drawn(&saved);
    assert!(shows(&body, l10n::rules_outcome_not_saved()));
    assert!(shows(&body, l10n::rules_failure_unreachable()));

    saved.outcome = Some(RulesOutcome {
        serial: 4,
        transient: false,
        change: RulesChangeKind::Save,
        result: RulesResult::AccountGone,
    });
    let (body, _) = drawn(&saved);
    assert!(!page::runs(&saved), "nothing runs");
    let gone = crate::ui::mailbox::tests::labels(body.upcast_ref())
        .into_iter()
        .find(|label| label.text() == l10n::rules_outcome_account_gone())
        .expect("said on the page");
    assert!(gone.has_css_class("error"), "drawn as a failure");

    saved.outcome = Some(RulesOutcome {
        serial: 5,
        transient: true,
        change: RulesChangeKind::Toggle,
        result: RulesResult::Saved {
            not_kept: Vec::new(),
        },
    });
    let (body, _) = drawn(&saved);
    assert!(
        !shows(&body, l10n::rules_outcome_saved()),
        "a confirmation is a toast, never a line on the page"
    );
    saved.refresh = RUNNING;
    assert!(page::runs(&saved), "a control that runs is work running");
}

/// While a toggle is written, the controls it holds keep their look, and New rule, held before
/// it began, is drawn held at once (`docs/waiting.md` rule 8).
fn quick_work_draws_held_only_what_it_held() {
    let (body, hold) = (
        gtk::Box::new(gtk::Orientation::Vertical, 0),
        controls::QuietHold::new("rule"),
    );
    let draw = |record: &RulesPage| {
        while let Some(child) = body.first_child() {
            body.remove(&child);
        }
        let (asked, keys) = (Asked::default(), page::keys(&record.rules));
        page::picker(&body, record, &actions(&asked, None));
        page::list(&body, record, &keys, &actions(&asked, None));
        hold.follow(body.upcast_ref(), page::runs(record));
    };
    let mut idle = page(RulesListState::Listed);
    idle.add = Some(HELD);
    idle.rules = vec![RuleRow {
        toggle: Some(FREE),
        delete: Some(FREE),
        ..rule("r1")
    }];
    draw(&idle);
    let mut writing = idle.clone();
    writing.picker = HELD;
    writing.rules = vec![RuleRow {
        toggle: Some(RUNNING),
        delete: Some(HELD),
        ..rule("r1")
    }];
    draw(&writing);
    let quiet = |name: &str| {
        named::<gtk::Widget>(&body, name)
            .unwrap_or_else(|| panic!("{name}"))
            .has_css_class(controls::QuietHold::class())
    };
    assert!(
        quiet("rule-r1-delete") && quiet("rules-account"),
        "held by the work"
    );
    assert!(!quiet("rules-new"), "held before the work began");
}
