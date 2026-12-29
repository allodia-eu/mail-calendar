//! The pane under the list header: the message list, the Outbox's list, and the notice that
//! stands in for an empty folder, as the pages of one stack.
//!
//! Split from [`super::shell`] to keep each file under the 500-line limit.

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::QueuedRow;

use super::{
    AppInput, AppModel,
    mailbox_empty::{MailboxNotice, shows_placeholder},
    mailbox_list::{ListIdentity, MessageList},
    outbox,
    selection_input::{selection_gesture, selection_keys, sync_list},
    timestamps::MailClock,
};
use crate::l10n;

pub(super) struct MessagePane {
    stack: gtk::Stack,
    messages: MessageList,
    /// The Outbox's own list, which stands where the messages do while the Outbox is open.
    outbox_list: gtk::ListBox,
    notice: MailboxNotice,
    /// The Outbox rows drawn, so a render that changes none leaves the list alone.
    rendered_outbox: Option<Vec<QueuedRow>>,
}

impl MessagePane {
    pub(super) fn new(sender: &relm4::Sender<AppInput>) -> Self {
        let messages = MessageList::new(sender);
        let view = messages.widget();
        // Several rows may be picked, so a selection is the platform's own selected state rather
        // than a colour we paint: a screen reader reads it, and Shift+arrow extends it
        // (`docs/list-selection.md`, rule 11). The widget still holds no selection of its own;
        // `sync_selection` draws the model's onto it after every render.
        view.add_css_class("boxed-list");
        view.update_property(&[
            AccessibleProperty::Label(l10n::a11y_message_list()),
            AccessibleProperty::MultiSelectable(true),
        ]);
        view.set_widget_name("message-list");
        selection_gesture(&messages, sender);
        selection_keys(&messages, sender);
        // A `GtkListView` virtualises only when it is the scroller's own child.
        let message_scroll = gtk::ScrolledWindow::new();
        message_scroll.set_min_content_width(340);
        message_scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        message_scroll.set_child(Some(view));
        let outbox_list = gtk::ListBox::new();
        outbox_list.set_selection_mode(gtk::SelectionMode::Multiple);
        outbox_list.add_css_class("boxed-list");
        outbox_list.update_property(&[AccessibleProperty::Label(l10n::a11y_message_list())]);
        outbox_list.set_widget_name("outbox-list");
        let outbox_scroll = gtk::ScrolledWindow::new();
        outbox_scroll.set_min_content_width(340);
        outbox_scroll.set_child(Some(&outbox_list));
        let empty_page = adw::Bin::new();
        let stack = gtk::Stack::new();
        stack.add_named(&message_scroll, Some("mail"));
        stack.add_named(&outbox_scroll, Some("outbox"));
        stack.add_named(&empty_page, Some("empty"));
        let notice = MailboxNotice::new(&empty_page, &message_scroll, messages.loaded(), sender);
        Self {
            stack,
            messages,
            outbox_list,
            notice,
            rendered_outbox: None,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Stack {
        &self.stack
    }

    /// Draws the pane from `model`, and the model's selection onto the list.
    pub(super) fn render(
        &mut self,
        model: &AppModel,
        clock: &MailClock,
        sender: &relm4::Sender<AppInput>,
    ) {
        // Whatever the rows did: the notice follows the reason and the folder, which a list that
        // stays empty can change under unchanged rows.
        self.notice.fed(model.snapshot.fed_revision());
        self.notice.render(&model.snapshot);
        let shown = if model.snapshot.showing_outbox {
            // One pane, two lists. The Outbox holds no stored mail, so the message list is
            // emptied: returning to mail then builds it from scratch rather than from rows that
            // are no longer on screen.
            self.messages.clear();
            if self.rendered_outbox.as_ref() != Some(&model.snapshot.outbox) {
                outbox::render(&self.outbox_list, &model.snapshot, sender);
                self.rendered_outbox = Some(model.snapshot.outbox.clone());
            }
            "outbox"
        } else {
            self.rendered_outbox = None;
            self.messages.render_list(
                &model.snapshot,
                &model.expanded_threads,
                clock,
                model.snapshot.fed_list().map_or_else(
                    || ListIdentity::of(&model.snapshot, model.search.query()),
                    ListIdentity::Fed,
                ),
            );
            if shows_placeholder(&model.snapshot) {
                "empty"
            } else {
                "mail"
            }
        };
        self.stack.set_visible_child_name(shown);
        // After the rows, always: a plain click has already moved the widget's own selection, and
        // this is what brings it back to what the model says (`selection_gesture`).
        sync_list(&self.messages, model);
        self.messages.set_moves(model.move_context());
        self.messages.answer_menus_from(model.app.as_ref());
    }
}
