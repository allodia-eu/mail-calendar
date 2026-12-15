//! The widget a `GtkListView` recycles for every row of the message list.
//!
//! A row widget is built once per *visible* row and bound to a different [`Entry`] each time the
//! list scrolls, so nothing about a message may live in the widget: the entry says what is drawn,
//! what the row opens, which message its menu and its drag are about, and the widget reads it at
//! the moment it is asked. What the widget keeps is its controllers and its parts (the avatar,
//! the unread dot, the badges and icons), built once: a bind draws into them and shows or hides
//! each, and builds nothing.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};

use adw::prelude::*;
use mailcal_bindings::{LabelLook, SelectedRow};

use super::{
    AppInput,
    folder_actions::Dragged,
    folder_drag::{self, PaneDrag},
    label_chip::Chips,
    label_picker::LabelInput,
    mail_actions_menu::{self, MenuRow},
    mailbox::{RowMenus, ThreadKey, weight_class},
    mailbox_display::{DisplayMessage, DisplayRow},
    mailbox_empty,
    mailbox_entries::{Entry, Kind, MessageTarget},
    mailbox_lead::{Action, Lead},
    mailbox_row_parts::{Suffixes, Trailing},
    timestamps::MailClock,
};

thread_local! {
    /// Every live row, by the widget that fills its list item. How a position in the list, or a
    /// widget the test agent found, leads back to the row and so to the entry it shows.
    static ROWS: RefCell<HashMap<gtk::Widget, Weak<Row>>> = RefCell::new(HashMap::new());
}

pub(super) struct Row {
    item: gtk::ListItem,
    root: gtk::Box,
    lead: Lead,
    title: gtk::Label,
    subtitle: gtk::Label,
    /// The labels the message carries, beside the sender.
    chips: Chips,
    suffixes: Suffixes,
    /// The message or conversation the ⋯ menu is about.
    menu_for: MenuRow,
    entry: RefCell<Option<Entry>>,
    /// What activating the row does; the conversation chevron does it too.
    activation: Action,
    /// What the avatar's button does.
    open: Action,
    sender: relm4::Sender<AppInput>,
}

impl Row {
    /// Builds the widget for `item`, and its controllers.
    pub(super) fn new(
        item: &gtk::ListItem,
        menus: &RowMenus,
        sender: &relm4::Sender<AppInput>,
    ) -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        root.add_css_class("mailcal-mail-row");
        let (activation, open) = (Action::default(), Action::default());
        let lead = Lead::new(&activation, &open);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        let title = text_label("mailcal-title");
        let subtitle = text_label("dim-label");
        let chips = Chips::new(false);
        subtitle.set_hexpand(true);
        let under = gtk::Box::new(gtk::Orientation::Vertical, 4);
        under.append(&subtitle);
        under.append(chips.widget());
        text.append(&title);
        text.append(&under);
        let ends = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        ends.set_valign(gtk::Align::Center);
        let suffixes = Suffixes::new(&ends);
        let menu_for: MenuRow = Rc::default();
        root.append(lead.widget());
        root.append(&text);
        root.append(&ends);
        root.append(&mail_actions_menu::row_menu_button(
            &root, &menu_for, menus, sender,
        ));
        item.set_child(Some(&root));
        let row = Rc::new(Self {
            item: item.clone(),
            root: root.clone(),
            lead,
            title,
            subtitle,
            chips,
            suffixes,
            menu_for,
            entry: RefCell::new(None),
            activation,
            open,
            sender: sender.clone(),
        });
        row.listen_for_double_click();
        row.drag_from_here();
        ROWS.with(|rows| {
            rows.borrow_mut().insert(root.upcast(), Rc::downgrade(&row));
        });
        row
    }

    /// The row whose widget is `widget` or holds it, if any.
    pub(super) fn containing(widget: &gtk::Widget) -> Option<Rc<Self>> {
        let mut current = Some(widget.clone());
        while let Some(widget) = current {
            let found = ROWS.with(|rows| rows.borrow().get(&widget).and_then(Weak::upgrade));
            if found.is_some() {
                return found;
            }
            current = widget.parent();
        }
        None
    }

    /// The row whose list item `widget` is, or that holds it.
    pub(super) fn of_item(widget: &gtk::Widget) -> Option<Rc<Self>> {
        Self::containing(widget).or_else(|| Self::containing(&widget.first_child()?))
    }

    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    /// The row a list item widget holds; not the row's own content, nor a widget inside it.
    pub(super) fn held_by(widget: &gtk::Widget) -> Option<Rc<Self>> {
        let child = widget.first_child()?;
        ROWS.with(|rows| rows.borrow().get(&child).and_then(Weak::upgrade))
    }

    /// Takes the row's widget out of the registry, when its list item is torn down.
    pub(super) fn forget(&self) {
        ROWS.with(|rows| {
            rows.borrow_mut()
                .remove(self.root.upcast_ref::<gtk::Widget>())
        });
    }

    /// The widget that draws the row's entry, for a test to read what is on screen.
    #[cfg(test)]
    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    #[cfg(test)]
    pub(super) fn item(&self) -> &gtk::ListItem {
        &self.item
    }

    pub(super) fn position(&self) -> Option<usize> {
        let position = self.item.position();
        (position != gtk::INVALID_LIST_POSITION).then_some(position as usize)
    }

    pub(super) fn entry(&self) -> Option<Entry> {
        self.entry.borrow().clone()
    }

    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    pub(super) fn is_selected(&self) -> bool {
        self.item.is_selected()
    }

    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    /// Whether this row is a conversation that is open, or `None` for a row that is not one.
    pub(super) fn expanded(&self) -> Option<bool> {
        match self.entry.borrow().as_ref().map(|entry| &entry.kind) {
            Some(Kind::Conversation { expanded, .. }) => Some(*expanded),
            _ => None,
        }
    }

    /// What activating the row does: a click, Enter, or the test agent's press.
    pub(super) fn activate(&self) {
        let activation = self.activation.borrow().clone();
        if let Some(activation) = activation {
            activation();
        }
    }

    /// Draws `entry` into this row.
    pub(super) fn bind(&self, entry: &Entry, sender: &relm4::Sender<AppInput>) {
        self.entry.replace(Some(entry.clone()));
        self.menu_for.replace(selected_row(entry));
        self.activation.replace(None);
        let (selectable, activatable) = match &entry.kind {
            Kind::Footer(_) => (false, false),
            Kind::Member { .. } => (false, true),
            Kind::Message { .. } | Kind::Conversation { .. } => (true, true),
        };
        self.item.set_selectable(selectable);
        self.item.set_activatable(activatable);
        self.item.set_focusable(selectable || activatable);
        match &entry.kind {
            Kind::Footer(data) => {
                // The footer speaks for itself; a recycled row must not keep a message's name.
                self.item.set_accessible_label("");
                self.item.set_accessible_description("");
                self.item
                    .set_child(Some(&mailbox_empty::footer_widget(data, sender)));
            }
            Kind::Message { row, target } => {
                self.show_content(&entry.kind);
                self.show_message(row, target);
            }
            Kind::Conversation {
                row,
                thread,
                expanded,
            } => {
                self.show_content(&entry.kind);
                self.show_conversation(row, thread, *expanded);
            }
            Kind::Member {
                message,
                target,
                clock,
            } => {
                self.show_content(&entry.kind);
                self.show_member(message, target, clock);
            }
        }
    }

    fn show_content(&self, kind: &Kind) {
        // Not again when it is the child already: a row drawn again where it stands keeps it.
        if self.item.child().as_ref() != Some(self.root.upcast_ref::<gtk::Widget>()) {
            self.item.set_child(Some(&self.root));
        }
        for class in ["mailcal-unread", "mailcal-read", "mailcal-thread-message"] {
            self.root.remove_css_class(class);
        }
        let name = match kind {
            Kind::Conversation { .. } => "conversation-row",
            Kind::Member { .. } => {
                self.root.add_css_class("mailcal-thread-message");
                "thread-message-row"
            }
            _ => "message-row",
        };
        self.root.set_widget_name(name);
        // The sender reads at the subject's weight; a message's preview does not.
        for class in ["mailcal-sender", "mailcal-preview"] {
            self.subtitle.remove_css_class(class);
        }
        self.subtitle.add_css_class(match kind {
            Kind::Member { .. } => "mailcal-preview",
            _ => "mailcal-sender",
        });
    }

    fn show_message(&self, row: &DisplayRow, target: &MessageTarget) {
        self.show_text(&row.title, &row.subtitle, row.unread);
        self.show_labels(&target.opened.account, &row.labels, row.more_labels);
        let activate = open_listed(target, &self.sender);
        self.lead.show(None, row.unread, &row.avatar, 36);
        self.open.replace(Some(Rc::clone(&activate)));
        self.activation.replace(Some(activate));
        self.show_summary(row, None);
    }

    fn show_conversation(&self, row: &DisplayRow, thread: &ThreadKey, expanded: bool) {
        self.show_text(&row.title, &row.subtitle, row.unread);
        self.show_labels(thread.account(), &row.labels, row.more_labels);
        // The row itself opens and folds the conversation, so the avatar's button is only what
        // assistive technology invokes to open it onto its newest message.
        let (input, key) = (self.sender.clone(), thread.clone());
        self.open.replace(Some(Rc::new(move || {
            input.emit(AppInput::OpenConversation(key.clone()));
        })));
        let (input, key) = (self.sender.clone(), thread.clone());
        self.activation.replace(Some(Rc::new(move || {
            input.emit(AppInput::SetThreadExpanded {
                thread: key.clone(),
                expanded: !expanded,
            });
        })));
        self.lead.show(Some(expanded), row.unread, &row.avatar, 36);
        self.show_summary(row, (row.count > 1).then_some(row.count));
    }

    fn show_member(&self, message: &DisplayMessage, target: &MessageTarget, clock: &MailClock) {
        self.show_text(&message.from, &message.preview, message.unread);
        self.show_labels(&target.opened.account, &message.labels, message.more_labels);
        let activate = open_listed(target, &self.sender);
        self.lead.show(None, message.unread, &message.avatar, 32);
        self.open.replace(Some(Rc::clone(&activate)));
        self.activation.replace(Some(activate));
        self.suffixes.show(&Trailing {
            count: None,
            sent: message.outgoing,
            draft: message.draft,
            importance: message.importance,
            flagged: message.flagged,
            has_attachment: message.has_attachment,
            date: &clock.relative_date(&message.date),
        });
    }

    fn show_summary(&self, row: &DisplayRow, count: Option<u32>) {
        self.suffixes.show(&Trailing {
            count,
            sent: false,
            draft: false,
            importance: row.importance,
            flagged: row.flagged,
            has_attachment: row.has_attachment,
            date: &row.clock.relative_date(&row.date),
        });
    }

    /// Draws the labels the row carries; a press on one searches for it in the row's account.
    fn show_labels(&self, account: &str, labels: &[LabelLook], more: u32) {
        let (input, account) = (self.sender.clone(), account.to_owned());
        self.chips.show(
            labels,
            more,
            Rc::new(move |label| {
                input.emit(AppInput::Label(LabelInput::Search {
                    account: account.clone(),
                    label: label.id.clone(),
                    name: label.name.clone(),
                }));
            }),
        );
    }

    fn show_text(&self, title: &str, subtitle: &str, unread: bool) {
        self.title.set_text(title);
        self.subtitle.set_text(subtitle);
        // The list item is what a screen reader lands on, and it takes no name from its child.
        self.item.set_accessible_label(title);
        self.item.set_accessible_description(subtitle);
        self.root.add_css_class(weight_class(unread));
    }

    /// A double-click on a message row opens it in a window of its own
    /// (`docs/reading-window.md`).
    ///
    /// Bound to the row rather than to the list, which is what keeps it off a conversation's
    /// header. The second press claims its sequence, so the list item beneath does not also
    /// activate the row a second time.
    fn listen_for_double_click(self: &Rc<Self>) {
        let click = gtk::GestureClick::new();
        click.set_button(gtk::gdk::BUTTON_PRIMARY);
        let row = Rc::downgrade(self);
        click.connect_pressed(move |gesture, presses, _, _| {
            if presses != 2 {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            let Some(row) = row.upgrade() else {
                return;
            };
            if let Some(target) = row.entry().as_ref().and_then(message_target) {
                row.sender
                    .emit(AppInput::OpenMessageInWindow(Box::new(target.opened)));
            }
        });
        self.root.add_controller(click);
    }

    /// Lets the row be dragged onto a folder (`docs/folder-pane.md`, rule 24). A selected row
    /// takes the selection with it, which the model decides at the drop.
    fn drag_from_here(self: &Rc<Self>) {
        let row = Rc::downgrade(self);
        folder_drag::source_of(&self.root, move || {
            let entry = row.upgrade()?.entry()?;
            let (account, selected) = match entry.kind {
                Kind::Conversation { thread, .. } => {
                    (thread.account().to_owned(), thread.selected_row())
                }
                Kind::Message { target, .. } | Kind::Member { target, .. } => {
                    (target.opened.account.clone(), target.selected)
                }
                Kind::Footer(_) => return None,
            };
            Some(PaneDrag {
                account,
                dragged: Dragged::Mail(selected),
            })
        });
    }
}

#[cfg(any(debug_assertions, feature = "dev-harness"))]
/// Activates the message list row `widget` is, as a click on it does, and answers whether it is
/// one. How the test agent presses a row of a list that holds no widget per row.
pub(crate) fn press_row(widget: &gtk::Widget) -> bool {
    Row::held_by(widget).map(|row| row.activate()).is_some()
}

#[cfg(any(debug_assertions, feature = "dev-harness"))]
/// What a message list row says to a person, for the test agent to find it by: the two lines it
/// shows. `None` for anything but the list item that holds a row, so a row is one element to find
/// and not the item, its content and its labels at once.
pub(crate) fn row_texts(widget: &gtk::Widget) -> Option<Vec<String>> {
    let row = Row::held_by(widget)?;
    Some(vec![
        row.title.text().to_string(),
        row.subtitle.text().to_string(),
    ])
}

#[cfg(any(debug_assertions, feature = "dev-harness"))]
/// What the test agent reports of a message list row: whether it is selected, and for a
/// conversation whether it is open.
pub(crate) struct RowState {
    pub(crate) selected: bool,
    pub(crate) expanded: Option<bool>,
}

#[cfg(any(debug_assertions, feature = "dev-harness"))]
pub(crate) fn row_state(widget: &gtk::Widget) -> Option<RowState> {
    let row = Row::held_by(widget)?;
    Some(RowState {
        selected: row.is_selected(),
        expanded: row.expanded(),
    })
}

/// What opens a message row's message, or resumes it in a composer when the row says it is a
/// draft, wherever it is listed (`docs/drafts.md`).
fn open_listed(target: &MessageTarget, sender: &relm4::Sender<AppInput>) -> Rc<dyn Fn()> {
    let (input, target) = (sender.clone(), target.clone());
    Rc::new(move || {
        input.emit(AppInput::OpenListedMessage {
            message: Box::new(target.opened.clone()),
            draft: target.draft,
        });
    })
}

fn message_target(entry: &Entry) -> Option<MessageTarget> {
    match &entry.kind {
        Kind::Message { target, .. } | Kind::Member { target, .. } => Some(target.clone()),
        _ => None,
    }
}

/// The row the ⋯ menu is about, as the core names it.
fn selected_row(entry: &Entry) -> Option<SelectedRow> {
    match &entry.kind {
        Kind::Conversation { thread, .. } => Some(thread.selected_row()),
        Kind::Message { target, .. } | Kind::Member { target, .. } => Some(target.selected.clone()),
        Kind::Footer(_) => None,
    }
}

/// A one line label of the server's own text, which must never be read as markup.
fn text_label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.set_use_markup(false);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_single_line_mode(true);
    label.add_css_class(class);
    label
}
