//! The widgets at the end of a message row, built once with the row and drawn into on every bind.
//!
//! A `GtkListView` rebinds a row it has realised each time the list scrolls or another folder
//! takes the rows' place, so a bind that built these anew would pay for every badge and icon of
//! every row in view each time. Each part is kept and shown or hidden.

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::MessageImportance;

use super::mailbox::{badge, meta_label};
use crate::{l10n, ui::icons};

/// What the end of a row says.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact the row draws; `sent` and `draft` never both hold"
)]
pub(super) struct Trailing<'a> {
    /// A conversation's message count, when it has more than one.
    pub(super) count: Option<u32>,
    pub(super) sent: bool,
    pub(super) draft: bool,
    pub(super) importance: MessageImportance,
    pub(super) flagged: bool,
    pub(super) has_attachment: bool,
    pub(super) date: &'a str,
}

pub(super) struct Suffixes {
    count: gtk::Label,
    sent: gtk::Label,
    draft: gtk::Label,
    importance: gtk::Image,
    flag: gtk::Image,
    attachment: gtk::Image,
    date: gtk::Label,
}

impl Suffixes {
    /// Builds every part, hidden, into `into`.
    pub(super) fn new(into: &gtk::Box) -> Self {
        let flag = gtk::Image::from_icon_name(icons::FLAG);
        flag.set_tooltip_text(Some(l10n::a11y_flagged()));
        flag.update_property(&[AccessibleProperty::Label(l10n::a11y_flagged())]);
        let attachment = gtk::Image::from_icon_name(icons::ATTACHMENT);
        attachment.set_tooltip_text(Some(l10n::a11y_has_attachment()));
        let parts = Self {
            count: badge(""),
            sent: badge(l10n::thread_sent()),
            draft: badge(l10n::thread_draft()),
            importance: gtk::Image::new(),
            flag,
            attachment,
            date: meta_label(""),
        };
        for part in parts.all() {
            part.set_visible(false);
            into.append(part);
        }
        parts
    }

    fn all(&self) -> [&gtk::Widget; 7] {
        [
            self.count.upcast_ref(),
            self.sent.upcast_ref(),
            self.draft.upcast_ref(),
            self.importance.upcast_ref(),
            self.flag.upcast_ref(),
            self.attachment.upcast_ref(),
            self.date.upcast_ref(),
        ]
    }

    pub(super) fn show(&self, trailing: &Trailing<'_>) {
        match trailing.count {
            Some(count) => {
                let spoken = l10n::mailbox_count_messages(i64::from(count));
                self.count.set_text(&count.to_string());
                self.count.set_tooltip_text(Some(&spoken));
                self.count
                    .update_property(&[AccessibleProperty::Label(&spoken)]);
                self.count.set_visible(true);
            }
            None => self.count.set_visible(false),
        }
        self.sent.set_visible(trailing.sent);
        self.draft.set_visible(trailing.draft);
        self.show_importance(trailing.importance);
        self.flag.set_visible(trailing.flagged);
        self.attachment.set_visible(trailing.has_attachment);
        self.date.set_text(trailing.date);
        self.date.set_visible(true);
    }

    fn show_importance(&self, importance: MessageImportance) {
        let (name, label, class) = match importance {
            MessageImportance::High => (
                icons::IMPORTANCE_HIGH,
                l10n::a11y_importance_high(),
                "error",
            ),
            MessageImportance::Low => (
                icons::IMPORTANCE_LOW,
                l10n::a11y_importance_low(),
                "dim-label",
            ),
            MessageImportance::Normal => {
                self.importance.set_visible(false);
                return;
            }
        };
        if self.importance.icon_name().as_deref() != Some(name) {
            self.importance.set_icon_name(Some(name));
            for other in ["error", "dim-label"] {
                self.importance.remove_css_class(other);
            }
            self.importance.add_css_class(class);
            self.importance.set_tooltip_text(Some(label));
            self.importance
                .update_property(&[AccessibleProperty::Label(label)]);
        }
        self.importance.set_visible(true);
    }
}
