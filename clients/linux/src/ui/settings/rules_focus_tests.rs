//! Where the focus goes back to on Settings → Rules, and the sign-in a failed read offers.
//!
//! Called from the crate's single `gtk::init` test, through [`super::tests::all`].

use adw::prelude::*;
use mailcal_bindings::{RuleRow, RulesFailure, RulesListState, RulesRemedy};

use super::{
    focus::{self, Pending},
    page,
    tests::{FREE, HELD, drawn, drawn_with, named, page as listing, rule, shows},
};
use crate::l10n;

pub(super) fn all() {
    a_control_is_found_again_by_its_rule();
    the_focus_follows_the_rule_and_falls_back_to_its_place();
    a_held_control_keeps_the_focus_owed_to_it();
    the_editor_hands_the_focus_to_the_rule_the_core_names();
    a_refused_permission_offers_the_account_pages_sign_in();
}

fn offering(id: &str, name: &str) -> RuleRow {
    RuleRow {
        name: Some(name.to_owned()),
        toggle: Some(FREE),
        edit: Some(FREE),
        move_up: Some(FREE),
        move_down: Some(FREE),
        delete: Some(FREE),
        ..rule(id)
    }
}

fn a_control_is_found_again_by_its_rule() {
    let rules = [offering("1", "News"), offering("2", "Bills")];
    let keys = page::keys(&rules);
    let read_again = RuleRow {
        id: "another listing".to_owned(),
        ..rules[0].clone()
    };
    assert_eq!(
        page::keys(&[read_again])[0],
        keys[0],
        "the core's key names a rule across reads, its id within one listing"
    );
    assert_eq!(
        focus::pending_of(&format!("rule-{}-down", keys[1]), &keys),
        Pending::Row {
            key: keys[1].clone(),
            index: 1,
            control: "down"
        }
    );
    assert_eq!(
        focus::pending_of("rules-new", &keys),
        Pending::Named("rules-new".to_owned())
    );
}

fn the_focus_follows_the_rule_and_falls_back_to_its_place() {
    let rules = vec![
        offering("1", "News"),
        offering("2", "Bills"),
        offering("3", "Lists"),
    ];
    let keys = page::keys(&rules);
    let moved_down = Pending::Row {
        key: keys[0].clone(),
        index: 0,
        control: "down",
    };
    let mut listed = listing(RulesListState::Listed);
    listed.rules = vec![rules[1].clone(), rules[0].clone(), rules[2].clone()];
    let (body, _) = drawn(&listed);
    let now = page::keys(&listed.rules);
    let found = focus::target(body.upcast_ref(), &moved_down, &now).expect("found");
    assert_eq!(
        found.widget_name(),
        format!("rule-{}-down", keys[0]),
        "the rule moved, and the focus with it"
    );

    listed.rules = vec![rules[1].clone(), rules[2].clone()];
    let (body, _) = drawn(&listed);
    let now = page::keys(&listed.rules);
    let found = focus::target(body.upcast_ref(), &moved_down, &now).expect("found");
    assert_eq!(
        found.widget_name(),
        format!("rule-{}-down", keys[1]),
        "a rule deleted hands the focus to the one in its place"
    );

    listed.rules.clear();
    let (body, _) = drawn(&listed);
    let found = focus::target(body.upcast_ref(), &moved_down, &[]).expect("found");
    assert_eq!(
        found.widget_name(),
        "rules-new",
        "the last rule gone: New rule"
    );
}

fn a_held_control_keeps_the_focus_owed_to_it() {
    let mut listed = listing(RulesListState::Listed);
    let held = RuleRow {
        toggle: Some(HELD),
        ..offering("1", "News")
    };
    listed.rules = vec![held];
    let (body, _) = drawn(&listed);
    let keys = page::keys(&listed.rules);
    let owed = Pending::Row {
        key: keys[0].clone(),
        index: 0,
        control: "toggle",
    };
    assert!(
        !focus::put_back(body.upcast_ref(), &owed, &keys),
        "owed until the change that holds it ends"
    );
}

fn the_editor_hands_the_focus_to_the_rule_the_core_names() {
    let mut closed = listing(RulesListState::Listed);
    closed.rules = vec![offering("1", "News"), offering("2", "Bills")];
    closed.focus_after_editor = Some("2".to_owned());
    let pending = focus::after_editor(&closed);
    assert_eq!(
        pending,
        Pending::Row {
            key: "2".to_owned(),
            index: 1,
            control: "edit"
        }
    );
    let (body, _) = drawn(&closed);
    let keys = page::keys(&closed.rules);
    let found = focus::target(body.upcast_ref(), &pending, &keys).expect("found");
    assert_eq!(found.widget_name(), "rule-2-edit");

    closed.focus_after_editor = None;
    assert_eq!(
        focus::after_editor(&closed),
        Pending::Named("rules-new".to_owned()),
        "a new rule cancelled, or none: New rule"
    );
}

fn a_refused_permission_offers_the_account_pages_sign_in() {
    let mut refused = listing(RulesListState::Failed {
        failure: RulesFailure::NotPermitted,
    });
    let (body, _) = drawn(&refused);
    assert!(named::<gtk::Button>(&body, "rules-sign-in-again").is_none());

    refused.remedy = Some(RulesRemedy::SignInAgain);
    let (body, asked) = drawn_with(&refused, Some("Waiting in the browser"));
    assert!(shows(&body, l10n::rules_sign_in_again_hint()));
    assert!(
        shows(&body, "Waiting in the browser"),
        "where the sign-in waits"
    );
    named::<gtk::Button>(&body, "rules-sign-in-again")
        .expect("Sign in again")
        .emit_clicked();
    assert_eq!(*asked.borrow(), ["sign in ada"]);
    assert!(named::<gtk::Button>(&body, "rules-try-again").is_some());
}
