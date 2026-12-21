//! A submenu of a row menu or of the command bar (`docs/row-actions.md`, rule 11). Every menu here
//! is a popover of buttons, so a submenu slides in where the menu's items stood, as a GTK popover
//! menu's submenu does: a row back to where it came from, titled by the item, then the core's
//! sections. Which submenu an item opens is the item's action: Labels or Move.

use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{RowAction, RowSubmenu, SelectedRow};

use super::{AppInput, folder_menu, labels_submenu, move_submenu};
use crate::{l10n, ui::icons};

/// Draws what the menu showed before, in place of the submenu.
pub(crate) type Back = Rc<dyn Fn()>;

/// The word of the item that opens `action`'s submenu, and the submenu's title: no ellipsis, for
/// it opens no dialog (`docs/labels.md`, rule 27).
pub(crate) fn title(action: RowAction) -> &'static str {
    if action == RowAction::MoveToFolder {
        l10n::action_move()
    } else {
        l10n::action_labels_menu()
    }
}

/// Draws `action`'s `submenu` over `rows` into `menu`, in place of what it held. With a `back`,
/// its first row leads there; without, the submenu is the whole menu.
pub(crate) fn draw(
    action: RowAction,
    menu: &gtk::Box,
    submenu: &RowSubmenu,
    rows: &[SelectedRow],
    back: Option<Back>,
    sender: &relm4::Sender<AppInput>,
) {
    if action == RowAction::MoveToFolder {
        move_submenu::draw(menu, submenu, rows, back, sender);
    } else {
        labels_submenu::draw(menu, submenu, rows, back, sender);
    }
}

/// The item that opens a submenu: its `word` and an arrow saying it leads on.
pub(crate) fn opener(word: &str) -> gtk::Button {
    let button = folder_menu::menu_item(word);
    if let Some(content) = button.child().and_downcast::<gtk::Box>() {
        content.append(&gtk::Image::from_icon_name(icons::NEXT));
    }
    button.update_property(&[
        AccessibleProperty::Label(word),
        AccessibleProperty::HasPopup(true),
    ]);
    button
}

/// Empties `menu`, then heads it with a row titled `word` that goes `back`, where there is one.
/// Returns what takes the focus: that row, or else the first item drawn after it.
pub(crate) fn begin(menu: &gtk::Box, word: &str, back: Option<Back>) -> Option<gtk::Button> {
    while let Some(child) = menu.first_child() {
        menu.remove(&child);
    }
    let back = back?;
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    heading.append(&gtk::Image::from_icon_name(icons::PREVIOUS));
    heading.append(&gtk::Label::new(Some(word)));
    let up = gtk::Button::new();
    up.set_child(Some(&heading));
    up.add_css_class("flat");
    up.update_property(&[AccessibleProperty::Label(word)]);
    up.connect_clicked(move |_| back());
    menu.append(&up);
    Some(up)
}

/// Gives the focus to the row `begin` returned, or else to the menu's first item.
pub(crate) fn focus(menu: &gtk::Box, up: Option<gtk::Button>) {
    match up {
        Some(up) => {
            up.grab_focus();
        }
        None => {
            if let Some(first) = menu.first_child() {
                first.grab_focus();
            }
        }
    }
}

/// Closes the popover `widget` sits in.
pub(crate) fn close_menu(widget: &impl IsA<gtk::Widget>) {
    if let Some(popover) = widget
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
    {
        popover.popdown();
    }
}

/// The account `row` is in.
pub(crate) fn account_of(row: &SelectedRow) -> String {
    match row {
        SelectedRow::Message { account, .. } | SelectedRow::Thread { account, .. } => {
            account.clone()
        }
    }
}

/// Opens `action`'s `submenu` over `rows` as a menu of its own under `anchor`: a bar button's.
pub(crate) fn pop_up(
    anchor: &gtk::Button,
    action: RowAction,
    submenu: &RowSubmenu,
    rows: &[SelectedRow],
    sender: &relm4::Sender<AppInput>,
) {
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    menu.set_margin_top(6);
    menu.set_margin_bottom(6);
    menu.set_margin_start(6);
    menu.set_margin_end(6);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    scroll.set_propagate_natural_width(true);
    scroll.set_max_content_height(MAX_HEIGHT);
    scroll.set_child(Some(&menu));
    let popover = gtk::Popover::new();
    popover.set_child(Some(&scroll));
    popover.set_parent(anchor);
    // Let go once closed, so each press builds the menu from the core's answer at that moment.
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        gtk::glib::idle_add_local_once(move || popover.unparent());
    });
    draw(action, &menu, submenu, rows, None, sender);
    popover.popup();
}

/// The tallest a bar button's menu grows before it scrolls: a long folder tree stays on screen.
const MAX_HEIGHT: i32 = 480;
