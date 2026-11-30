//! Mailbox-list pieces the list's rows and the pane beside it share: the conversation key, the
//! row skeleton and the small glyphs. The pane beside the list is [`super::folder_pane`].

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{
    MailboxListSnapshot, MessageImportance, SelectedRow, SnapshotRow, ThreadRow,
};

use super::model::{self, OpenedMessage};
pub(super) use super::{mail_actions_menu::RowMenus, mailbox_styles::install_styles};
use crate::l10n;

/// A conversation's identity in the list. Account-scoped, because a provider's thread id is
/// unique only *within* its account; two accounts in the unified view can carry the same one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ThreadKey {
    account: String,
    thread_id: String,
}

impl ThreadKey {
    pub(super) fn new(account: &str, thread_id: &str) -> Self {
        Self {
            account: account.to_owned(),
            thread_id: thread_id.to_owned(),
        }
    }

    /// The conversation's row, as the core names it.
    pub(super) fn selected_row(&self) -> SelectedRow {
        SelectedRow::Thread {
            account: self.account.clone(),
            thread_id: self.thread_id.clone(),
        }
    }

    pub(super) fn account(&self) -> &str {
        &self.account
    }

    pub(super) fn of(row: &ThreadRow) -> Self {
        Self::new(&row.account, &row.thread_id)
    }
}

/// The message selecting a conversation opens, and whether it is a draft
/// ([`model::representative`]). `None` once the conversation has left the list the key was
/// recorded against.
pub(crate) fn thread_representative(
    snapshot: &MailboxListSnapshot,
    thread: &ThreadKey,
) -> Option<(OpenedMessage, bool)> {
    snapshot.rows.iter().find_map(|row| match row {
        SnapshotRow::Thread { row } if &ThreadKey::of(row) == thread => {
            Some(model::representative(row, snapshot.showing_drafts))
        }
        _ => None,
    })
}

pub(super) fn clear(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

/// Builds a row whose text is plain, never Pango markup.
///
/// The flag has to be set **before** the text, and the property builder cannot promise that:
/// `g_object_new` applies properties in its own order, so `.subtitle(…).use_markup(false)` sets
/// the subtitle while markup is still on. libadwaita re-applies the labels when the flag flips,
/// so the row still *reads* correctly; but the first, markup-parsed attempt has already logged a
/// `Failed to set text … from markup` warning for every sender or subject containing an
/// ampersand. That noise lands in the diagnostic log a user attaches to a support request, where
/// it is indistinguishable from a real failure. Setters run in the order written.
pub(super) fn plain_text_row() -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row
}

pub(super) fn attachment_icon() -> gtk::Image {
    let icon = gtk::Image::from_icon_name(super::icons::ATTACHMENT);
    icon.set_tooltip_text(Some(l10n::a11y_has_attachment()));
    icon
}

/// The importance glyph, or `None` for normal, which draws none: red for high, as the mark
/// that asks for attention, and dimmed for low.
pub(super) fn importance_icon(importance: MessageImportance) -> Option<gtk::Image> {
    let (name, label, class) = match importance {
        MessageImportance::High => (
            super::icons::IMPORTANCE_HIGH,
            l10n::a11y_importance_high(),
            "error",
        ),
        MessageImportance::Low => (
            super::icons::IMPORTANCE_LOW,
            l10n::a11y_importance_low(),
            "dim-label",
        ),
        MessageImportance::Normal => return None,
    };
    let icon = gtk::Image::from_icon_name(name);
    icon.add_css_class(class);
    icon.set_tooltip_text(Some(label));
    icon.update_property(&[AccessibleProperty::Label(label)]);
    Some(icon)
}

pub(super) fn flag_icon() -> gtk::Image {
    let icon = gtk::Image::from_icon_name(super::icons::FLAG);
    icon.set_tooltip_text(Some(l10n::a11y_flagged()));
    icon.update_property(&[AccessibleProperty::Label(l10n::a11y_flagged())]);
    icon
}

/// A date, count or badge sits inside the row and would otherwise inherit an unread row's weight.
/// It is centred rather than filled, so a pill is the height of its text and not of the row.
pub(super) fn meta_label(text: &str) -> gtk::Label {
    let label = trailing_label(text);
    label.add_css_class("dim-label");
    label.add_css_class("mailcal-meta");
    label
}

pub(super) fn badge(text: &str) -> gtk::Label {
    let label = trailing_label(text);
    label.add_css_class("mailcal-badge");
    label
}

fn trailing_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("caption");
    label.set_valign(gtk::Align::Center);
    label
}

/// The conversation's length, as a pill. The digit alone is what the eye needs; the spoken and
/// hovered labels say what it counts.
pub(super) fn count_badge(count: u32) -> gtk::Label {
    let label = badge(&count.to_string());
    let spoken = l10n::mailbox_count_messages(i64::from(count));
    label.set_tooltip_text(Some(&spoken));
    label.update_property(&[AccessibleProperty::Label(&spoken)]);
    label
}

pub(super) fn weight_class(unread: bool) -> &'static str {
    if unread {
        "mailcal-unread"
    } else {
        "mailcal-read"
    }
}

#[cfg(test)]
#[path = "mailbox_cursor_tests.rs"]
mod cursor_tests;

#[cfg(test)]
#[path = "mailbox_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
#[path = "mailbox_test_tree.rs"]
pub(crate) mod test_tree;

#[cfg(test)]
#[path = "mailbox_thread_tests.rs"]
pub(crate) mod thread_tests;

#[cfg(test)]
#[path = "mailbox_update_tests.rs"]
mod update_tests;

#[cfg(test)]
#[path = "mailbox_conversation_tests.rs"]
mod conversation_tests;

#[cfg(test)]
#[path = "mailbox_window_tests.rs"]
pub(crate) mod window_tests;

/// The tree-walking helper the widget tests read a rendered page with, shared with the
/// Settings tests: what a label *shows* is the only honest assertion, wherever the widget came
/// from.
#[cfg(test)]
pub(crate) use tests::rendered_labels;
