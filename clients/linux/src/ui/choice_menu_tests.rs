//! A menu of choices names each item and marks the chosen one (`choice_menu`).
//!
//! Called from the crate's single `gtk::init` test (see [`crate::ui::mailbox::tests`]).

use adw::prelude::*;
use gtk::{AccessibleRole, glib};

use super::{Choice, ChoiceSection, set};

fn choice(word: &str, chosen: bool) -> Choice {
    Choice {
        word: word.to_owned(),
        action: "probe.pick".to_owned(),
        target: word.to_variant(),
        chosen,
    }
}

fn items(button: &gtk::MenuButton) -> Vec<gtk::Widget> {
    let content = button
        .popover()
        .and_then(|popover| popover.child())
        .expect("a menu");
    std::iter::successors(content.first_child(), gtk::Widget::next_sibling).collect()
}

/// What `button`'s menu offers: each choice's word, and whether it is the one in force.
pub(crate) fn offered(button: &gtk::MenuButton) -> Vec<(String, bool)> {
    items(button)
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk::Button>().ok())
        .map(|item| {
            let content = item
                .child()
                .and_downcast::<gtk::Box>()
                .expect("a mark and a word");
            let mark = content.first_child().expect("a mark");
            let word = mark
                .next_sibling()
                .and_downcast::<gtk::Label>()
                .expect("a word");
            (word.text().into(), mark.opacity() > 0.0)
        })
        .collect()
}

/// Each choice is a radio menu item that runs its action with its target, under its section's
/// heading and after a separator; the chosen one alone shows its mark, and every word starts at one
/// edge because an unchosen item keeps the mark's place.
pub(crate) fn each_choice_is_a_named_radio_item_that_runs_its_action() {
    let picked = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let action = gtk::gio::SimpleAction::new("pick", Some(glib::VariantTy::STRING));
    let noting = std::rc::Rc::clone(&picked);
    action.connect_activate(move |_, target| {
        if let Some(word) = target.and_then(glib::Variant::str) {
            noting.borrow_mut().push(word.to_owned());
        }
    });
    let group = gtk::gio::SimpleActionGroup::new();
    gtk::prelude::ActionMapExt::add_action(&group, &action);
    let button = gtk::MenuButton::new();
    button.insert_action_group("probe", Some(&group));
    let window = gtk::Window::builder().child(&button).build();
    set(
        &button,
        &[
            ChoiceSection {
                heading: Some("Filter by".to_owned()),
                choices: vec![choice("Unread", true), choice("Flagged", false)],
            },
            ChoiceSection {
                heading: None,
                choices: vec![choice("Newest first", false)],
            },
        ],
    );

    let drawn = items(&button);
    assert_eq!(
        drawn.len(),
        5,
        "heading, two choices, separator, one choice"
    );
    assert!(drawn[0].is::<gtk::Label>() && drawn[3].is::<gtk::Separator>());
    let choices: Vec<gtk::Button> = [1, 2, 4]
        .into_iter()
        .map(|at| drawn[at].clone().downcast::<gtk::Button>().unwrap())
        .collect();
    for button in &choices {
        assert_eq!(button.accessible_role(), AccessibleRole::MenuItemRadio);
    }
    let marks: Vec<f64> = choices
        .iter()
        .map(|button| {
            let content = button.child().and_downcast::<gtk::Box>().unwrap();
            content.first_child().unwrap().opacity()
        })
        .collect();
    assert_eq!(marks, [1.0, 0.0, 0.0], "only the chosen one shows its mark");

    choices[1].emit_clicked();
    while glib::MainContext::default().iteration(false) {}
    assert_eq!(*picked.borrow(), ["Flagged"]);
    window.destroy();
}
