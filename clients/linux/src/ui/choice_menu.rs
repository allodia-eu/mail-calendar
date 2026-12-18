//! A menu button's menu of choices, drawn as a popover of items rather than from a menu model.
//!
//! A model's items reach the accessibility bus without a name (`docs/client-traps.md`, "A menu
//! model's items have no name"). Here each item is a radio menu item named by its word, the chosen
//! one announced as checked, and it runs its owner's action with its target as a model's item
//! would.
//! Each word starts at the leading edge, after the check's place (`docs/row-actions.md`, rule 12).

use adw::prelude::*;
use gtk::{
    AccessibleRole,
    accessible::{Property as AccessibleProperty, State as AccessibleState},
    glib,
};

use crate::ui::{folder_menu, icons};

/// One choice: its word, the action it runs and that action's target, and whether it is the one
/// in force.
pub(crate) struct Choice {
    pub(crate) word: String,
    pub(crate) action: String,
    pub(crate) target: glib::Variant,
    pub(crate) chosen: bool,
}

/// The choices between two separators, under a heading where the menu names its sections.
pub(crate) struct ChoiceSection {
    pub(crate) heading: Option<String>,
    pub(crate) choices: Vec<Choice>,
}

/// Puts `sections` in `button`'s menu, in place of what it held.
pub(crate) fn set(button: &gtk::MenuButton, sections: &[ChoiceSection]) {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for margin in [
        gtk::Widget::set_margin_top,
        gtk::Widget::set_margin_bottom,
        gtk::Widget::set_margin_start,
        gtk::Widget::set_margin_end,
    ] {
        margin(content.upcast_ref(), 6);
    }
    for (index, section) in sections.iter().enumerate() {
        if index > 0 {
            content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        if let Some(heading) = &section.heading {
            let label = gtk::Label::new(Some(heading));
            label.set_xalign(0.0);
            label.add_css_class("heading");
            label.add_css_class("dim-label");
            label.set_margin_top(6);
            label.set_margin_bottom(3);
            label.set_margin_start(12);
            content.append(&label);
        }
        for choice in &section.choices {
            content.append(&item(choice));
        }
    }
    let popover = gtk::Popover::new();
    popover.set_child(Some(&content));
    button.set_popover(Some(&popover));
}

fn item(choice: &Choice) -> gtk::Button {
    let mark = gtk::Image::from_icon_name(icons::CHOSEN);
    // The mark keeps its place when the item is not chosen, so every word starts at one edge.
    mark.set_opacity(if choice.chosen { 1.0 } else { 0.0 });
    let word = gtk::Label::new(Some(&choice.word));
    word.set_xalign(0.0);
    word.set_hexpand(true);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&mark);
    content.append(&word);
    let button = gtk::Button::builder()
        .accessible_role(AccessibleRole::MenuItemRadio)
        .child(&content)
        .build();
    button.add_css_class("flat");
    button.add_css_class(folder_menu::MENU_ITEM);
    button.update_property(&[AccessibleProperty::Label(&choice.word)]);
    button.update_state(&[AccessibleState::Checked(if choice.chosen {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
    button.set_action_name(Some(&choice.action));
    button.set_action_target_value(Some(&choice.target));
    button.connect_clicked(|button| {
        if let Some(popover) = button
            .ancestor(gtk::Popover::static_type())
            .and_downcast::<gtk::Popover>()
        {
            popover.popdown();
        }
    });
    button
}

#[cfg(test)]
#[path = "choice_menu_tests.rs"]
pub(crate) mod tests;
