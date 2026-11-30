//! What every mail row leads with: a disclosure column, the unread dot, then the avatar carrying
//! the row's action. A conversation puts its chevron in the column; a message leaves it empty at
//! the same width, so dots, avatars and subjects stand in one column down the whole list, as the
//! folder pane's do and as the other desktops' lists do.

use std::{cell::RefCell, rc::Rc, sync::Once};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;

use super::{avatar, row_action};
use crate::{l10n, ui::icons};

/// A chevron's style class: its glyph's own size, with a target no smaller than the theme's.
const DISCLOSURE: &str = "mailcal-list-disclosure";

thread_local! {
    /// Every chevron in the list and every empty slot standing in for one, all as wide as the
    /// widest.
    static COLUMN: gtk::SizeGroup = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
}

fn install_styles() {
    static INSTALLED: Once = Once::new();
    if let Some(display) = gtk::gdk::Display::default() {
        INSTALLED.call_once(|| {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(&format!(
                "button.{DISCLOSURE} {{ min-width: 24px; min-height: 24px; padding: 0; }}"
            ));
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        });
    }
}

/// What a button in a row does, which the row replaces on every bind: the buttons are built
/// once and read it when pressed.
pub(super) type Action = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

fn press(action: &Action) {
    let held = action.borrow().clone();
    if let Some(held) = held {
        held();
    }
}

/// The row's lead: the disclosure column (a conversation's chevron, or an empty slot as wide as
/// one), the unread dot, then the avatar carrying the row's action. One box of this file's own,
/// so a message row and a conversation row space the three alike.
///
/// Built once with the row: [`Lead::show`] changes what each part says.
pub(super) struct Lead {
    root: gtk::Box,
    slot: gtk::Box,
    chevron: gtk::Button,
    dot: avatar::UnreadDot,
    face: avatar::Face,
}

impl Lead {
    /// `toggle` is what the chevron does, `open` what the avatar's button does.
    pub(super) fn new(toggle: &Action, open: &Action) -> Self {
        install_styles();
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        root.set_valign(gtk::Align::Center);
        let slot = gtk::Box::builder()
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        let chevron = gtk::Button::new();
        chevron.add_css_class("flat");
        chevron.add_css_class(DISCLOSURE);
        chevron.set_valign(gtk::Align::Center);
        let pressed = Rc::clone(toggle);
        chevron.connect_clicked(move |_| press(&pressed));
        COLUMN.with(|column| {
            column.add_widget(&slot);
            column.add_widget(&chevron);
        });
        let dot = avatar::UnreadDot::new();
        let face = avatar::Face::new();
        let pressed = Rc::clone(open);
        let button = row_action::open_button(face.widget(), move || press(&pressed));
        root.append(&slot);
        root.append(&chevron);
        root.append(dot.widget());
        root.append(&button);
        Self {
            root,
            slot,
            chevron,
            dot,
            face,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Draws the lead: `expanded` is `Some` for a conversation, which gets its chevron.
    pub(super) fn show(
        &self,
        expanded: Option<bool>,
        unread: bool,
        sender: &avatar::AvatarData,
        size: i32,
    ) {
        self.slot.set_visible(expanded.is_none());
        self.chevron.set_visible(expanded.is_some());
        if let Some(expanded) = expanded {
            show_state(&self.chevron, expanded);
        }
        self.dot.set(unread);
        self.face.set(sender, size);
    }
}

fn show_state(button: &gtk::Button, expanded: bool) {
    let icon = if expanded {
        icons::EXPANDED
    } else {
        icons::COLLAPSED
    };
    if button.icon_name().as_deref() == Some(icon) {
        return;
    }
    button.set_icon_name(icon);
    let spoken = if expanded {
        l10n::a11y_collapse_conversation()
    } else {
        l10n::a11y_expand_conversation()
    };
    button.set_tooltip_text(Some(spoken));
    button.update_property(&[AccessibleProperty::Label(spoken)]);
}
