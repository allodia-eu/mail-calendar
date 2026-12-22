//! The context menu a folder-pane row carries (`docs/folder-pane.md`, rule 23): right click, a
//! long press, or the Menu key and Shift+F10 on a focused row.
//!
//! Which items it holds is `folder_actions::folder_menu`; this file only offers them and reports
//! the one chosen.

use std::rc::Rc;

use adw::prelude::*;

use super::folder_actions::FolderMenuItem;

/// Gives `row` a context menu of `items`, calling `chosen` with the one picked. A row with no items
/// gets no menu at all, so right click there does nothing rather than open an empty popover.
pub(crate) fn attach(
    row: &adw::ActionRow,
    items: Vec<FolderMenuItem>,
    chosen: impl Fn(FolderMenuItem, &adw::ActionRow) + 'static,
) {
    if items.is_empty() {
        return;
    }
    let chosen = Rc::new(chosen);
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    menu.set_margin_top(6);
    menu.set_margin_bottom(6);
    menu.set_margin_start(6);
    menu.set_margin_end(6);
    let popover = gtk::Popover::new();
    popover.set_has_arrow(false);
    popover.set_child(Some(&menu));
    popover.set_parent(row);
    for item in items {
        let button = menu_item(item.label());
        let (popover, chosen, row) = (popover.clone(), chosen.clone(), row.clone());
        button.connect_clicked(move |_| {
            popover.popdown();
            chosen(item, &row);
        });
        menu.append(&button);
    }

    let at_pointer = popover.clone();
    let from_keyboard = popover.clone();
    on_menu_request(
        row,
        move |x, y| {
            // Truncating a pointer position to a whole pixel is what a pointing rectangle is.
            #[allow(clippy::cast_possible_truncation)]
            at_pointer.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            at_pointer.popup();
        },
        move || {
            from_keyboard.set_pointing_to(None);
            from_keyboard.popup();
        },
    );
    row.connect_destroy(move |_| {
        popover.popdown();
        popover.unparent();
    });
}

/// Calls `at_pointer` with the position a right click or a long press asked for a menu at on
/// `widget`, and `from_keyboard` when its Menu key or Shift+F10 did. The press is claimed, so a
/// row inside `widget` that has a menu of its own answers first and `widget` does not.
/// An item of a context menu: its word at the start, as every platform's own menus draw theirs
/// (`docs/row-actions.md`, rule 12). The word sits in a box, as a submenu's word sits beside its
/// arrow, so the theme pads every item alike and their words line up.
pub(crate) fn menu_item(word: &str) -> gtk::Button {
    let label = gtk::Label::new(Some(word));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.append(&label);
    let button = gtk::Button::new();
    button.set_child(Some(&content));
    button.add_css_class("flat");
    button.add_css_class(MENU_ITEM);
    button
}

/// What makes a flat button a menu item: GNOME's menus draw their words in the regular weight,
/// where a button's are bold (`mailbox_styles`).
pub(crate) const MENU_ITEM: &str = "mailcal-menu-item";

pub(crate) fn on_menu_request(
    widget: &impl IsA<gtk::Widget>,
    at_pointer: impl Fn(f64, f64) + 'static,
    from_keyboard: impl Fn() + 'static,
) {
    let at_pointer = Rc::new(at_pointer);
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    let at = at_pointer.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        at(x, y);
    });
    widget.add_controller(click);
    let press = gtk::GestureLongPress::new();
    press.set_touch_only(true);
    press.connect_pressed(move |gesture, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        at_pointer(x, y);
    });
    widget.add_controller(press);
    let keys = gtk::ShortcutController::new();
    let action = gtk::CallbackAction::new(move |_, _| {
        from_keyboard();
        gtk::glib::Propagation::Stop
    });
    for trigger in ["Menu", "<Shift>F10"] {
        if let Some(trigger) = gtk::ShortcutTrigger::parse_string(trigger) {
            keys.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(action.clone())));
        }
    }
    widget.add_controller(keys);
}
