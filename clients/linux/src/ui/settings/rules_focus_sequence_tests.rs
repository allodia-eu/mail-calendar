//! The focus across a change on a row, as the page draws it: on the pressed control, held on its
//! rule's row while the change runs, back on the same control of the same rule once it ends, else
//! on the rule now in its place, else on New rule.
//!
//! Drawn in a window on screen, since only a window holds a focus. Called from the crate's single
//! `gtk::init` test, through [`super::tests::all`].

use adw::prelude::*;
use mailcal_bindings::{ControlState, RuleRow, RulesListState};

use super::{
    focus::{self, Owed},
    focus_tests::offering,
    page,
    tests::{Asked, HELD, RUNNING, actions, page as listing},
};

pub(super) fn all() {
    a_toggle_keeps_the_focus_on_its_rule();
    a_move_takes_the_focus_with_the_rule();
    a_deleted_rule_hands_the_focus_to_the_one_in_its_place_then_new_rule();
}

/// A list drawn in a window as the page's redraw draws it: noting the focus, drawing the list,
/// putting the focus back.
struct Screen {
    window: gtk::Window,
    list: gtk::Box,
    keys: Vec<String>,
    owed: Owed,
}

impl Screen {
    fn new(rules: &[RuleRow]) -> Self {
        let window = gtk::Window::new();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        window.set_child(Some(&list));
        window.present();
        let mut screen = Self {
            window,
            list,
            keys: Vec::new(),
            owed: Owed::default(),
        };
        screen.draw(rules);
        screen
    }

    fn draw(&mut self, rules: &[RuleRow]) {
        self.owed
            .remember(&self.window, self.list.upcast_ref(), &self.keys);
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let mut shown = listing(RulesListState::Listed);
        shown.rules = rules.to_vec();
        self.keys = page::keys(rules);
        let actions = actions(&Asked::default(), None);
        page::list(&self.list, &shown, &self.keys, &actions);
        self.owed
            .put_back(&self.window, self.list.upcast_ref(), &self.keys);
    }

    fn press(&self, name: &str) {
        let control = focus::named(self.list.upcast_ref(), name).expect(name);
        assert!(control.grab_focus(), "{name} takes the focus");
    }

    fn focused(&self) -> String {
        GtkWindowExt::focus(&self.window)
            .map_or_else(String::new, |widget| widget.widget_name().to_string())
    }

    fn focused_row(&self) -> bool {
        GtkWindowExt::focus(&self.window).is_some_and(|widget| widget.is::<gtk::ListBoxRow>())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.window.close();
    }
}

type Control = fn(&mut RuleRow) -> &mut Option<ControlState>;

/// `rules` with every control held, and the one `control` names running on rule `at`.
fn running(rules: &[RuleRow], at: usize, control: Control) -> Vec<RuleRow> {
    let mut held = rules.to_vec();
    for rule in &mut held {
        for state in [
            &mut rule.toggle,
            &mut rule.edit,
            &mut rule.move_up,
            &mut rule.move_down,
            &mut rule.delete,
        ] {
            *state = state.map(|_| HELD);
        }
    }
    *control(&mut held[at]) = Some(RUNNING);
    held
}

fn three() -> Vec<RuleRow> {
    vec![
        offering("a", "News"),
        offering("b", "Bills"),
        offering("c", "Lists"),
    ]
}

fn a_toggle_keeps_the_focus_on_its_rule() {
    let rules = three();
    let mut screen = Screen::new(&rules);
    screen.press("rule-b-toggle");
    screen.draw(&running(&rules, 1, |rule| &mut rule.toggle));
    assert!(
        screen.focused_row(),
        "held on its row while the change runs"
    );
    assert!(screen.owed.owed().is_some());
    let mut done = rules;
    // The core's key names the rule through a switch and a rename.
    done[1].enabled = false;
    done[1].name = Some("Bills, renamed".to_owned());
    screen.draw(&done);
    assert_eq!(screen.focused(), "rule-b-toggle");
    assert_eq!(screen.owed.owed(), None, "settled");
}

fn a_move_takes_the_focus_with_the_rule() {
    let rules = three();
    let mut screen = Screen::new(&rules);
    screen.press("rule-a-down");
    screen.draw(&running(&rules, 0, |rule| &mut rule.move_down));
    let moved = [rules[1].clone(), rules[0].clone(), rules[2].clone()];
    screen.draw(&moved);
    assert_eq!(
        screen.focused(),
        "rule-a-down",
        "the rule moved, and the focus with it"
    );
}

fn a_deleted_rule_hands_the_focus_to_the_one_in_its_place_then_new_rule() {
    let rules = three();
    let mut screen = Screen::new(&rules);
    screen.press("rule-b-delete");
    screen.draw(&running(&rules, 1, |rule| &mut rule.delete));
    screen.draw(&[rules[0].clone(), rules[2].clone()]);
    assert_eq!(
        screen.focused(),
        "rule-c-delete",
        "the rule now in its place"
    );

    let only = [offering("a", "News")];
    let mut screen = Screen::new(&only);
    screen.press("rule-a-delete");
    screen.draw(&running(&only, 0, |rule| &mut rule.delete));
    screen.draw(&[]);
    assert_eq!(screen.focused(), "rules-new", "no rule left: New rule");
}
