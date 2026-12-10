//! The people in the reading header: who sent a message and who received it, each a target of
//! the menu the core defines (`../../../docs/reading-actions.md`, "People in the header").
//!
//! A person is a flat menu button, so the keyboard reaches it with Tab and opens it with Enter or
//! Space, a screen reader names it "Actions for" and the person's name, and a right click or the
//! Menu key opens it as well.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, gdk, glib};
use mailcal_bindings::{
    MailPerson, ReadingSnapshot,
    participant::{ParticipantAction, participant_actions, participant_new_message, people_fold},
};

use super::{AppInput, ReadingSource};
use crate::{l10n, ui::model::OpenedMessage};

/// One piece of a header line: words, or a person with a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    Text(String),
    Person { label: String, address: String },
}

/// A person as the header writes them: `Name <email>`, or the bare address.
fn person_piece(name: &str, address: &str) -> Piece {
    let label = if name.trim().is_empty() {
        address.to_owned()
    } else {
        format!("{name} <{address}>")
    };
    Piece::Person {
        label,
        address: address.to_owned(),
    }
}

fn person_of(person: &MailPerson) -> Piece {
    person_piece(&person.name, &person.address)
}

/// The sender line: the author, preceded by whoever sent it on their behalf. Before the body has
/// arrived the list row's name is all there is, and it has no address to act on.
pub(super) fn sender_pieces(reading: &ReadingSnapshot, opened: &OpenedMessage) -> Vec<Piece> {
    if reading.from.trim().is_empty() || reading.from_address.is_empty() {
        let text = if reading.from.trim().is_empty() {
            &opened.from
        } else {
            &reading.from
        };
        return vec![Piece::Text(text.clone())];
    }
    let author = person_piece(&reading.from_name, &reading.from_address);
    if reading.sent_by_address.is_empty() {
        return vec![author];
    }
    vec![
        person_piece(&reading.sent_by_name, &reading.sent_by_address),
        Piece::Text(l10n::reading_on_behalf_of().to_owned()),
        author,
    ]
}

/// A To, Cc or Bcc line: what is drawn at once, and the people the core folds behind "+N more".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) shown: Vec<Piece>,
    pub(super) folded: Vec<Piece>,
}

/// The To, Cc and Bcc lines, each only when it names someone; every person is a separate piece,
/// followed by a comma except the last, and as many as the core says are shown at once.
pub(super) fn recipient_lines(reading: &ReadingSnapshot) -> Vec<Line> {
    [
        (l10n::compose_to(), &reading.to_people),
        (l10n::compose_cc(), &reading.cc_people),
        (l10n::compose_bcc(), &reading.bcc_people),
    ]
    .into_iter()
    .filter(|(_, people)| !people.is_empty())
    .map(|(label, people)| {
        let mut line = vec![Piece::Text(format!("{label}:"))];
        let last = people.len() - 1;
        for (index, person) in people.iter().enumerate() {
            let mut piece = person_of(person);
            if index < last
                && let Piece::Person { label, .. } = &mut piece
            {
                label.push(',');
            }
            line.push(piece);
        }
        let shown = people_fold(u32::try_from(people.len()).unwrap_or(u32::MAX)).shown as usize;
        let folded = line.split_off(1 + shown);
        Line {
            shown: line,
            folded,
        }
    })
    .collect()
}

/// A wrapping line of [`Piece`]s, rebuilt only when they change so an open menu is not torn down
/// by a render that changed something else. The people the core folds sit behind one "+N more"
/// button that expands the line in place; a different message folds it again.
pub(super) struct PeopleLine {
    flow: adw::WrapBox,
    source: ReadingSource,
    drawn: RefCell<Option<Line>>,
    expanded: Cell<bool>,
}

impl PeopleLine {
    /// `from` is the sender's line, whose people are drawn bold; a recipient line's are regular.
    pub(super) fn new(source: ReadingSource, from: bool) -> Self {
        install_styles();
        // A run of text that wraps where it must: natural widths, the label first on its line.
        let flow = adw::WrapBox::new();
        flow.set_child_spacing(4);
        flow.set_line_spacing(0);
        flow.set_halign(gtk::Align::Start);
        flow.add_css_class(if from {
            "reading-from"
        } else {
            "reading-recipients"
        });
        flow.set_visible(false);
        Self {
            flow,
            source,
            drawn: RefCell::new(None),
            expanded: Cell::new(false),
        }
    }

    pub(super) fn widget(&self) -> &adw::WrapBox {
        &self.flow
    }

    pub(super) fn set(self: &Rc<Self>, line: &Line, sender: &relm4::Sender<AppInput>) {
        if self.drawn.borrow().as_ref() == Some(line) {
            return;
        }
        self.expanded.set(false);
        *self.drawn.borrow_mut() = Some(line.clone());
        self.rebuild(line, sender);
    }

    fn rebuild(self: &Rc<Self>, line: &Line, sender: &relm4::Sender<AppInput>) {
        while let Some(child) = self.flow.first_child() {
            self.flow.remove(&child);
        }
        let expanded = self.expanded.get();
        let pieces = line
            .shown
            .iter()
            .chain(line.folded.iter().filter(|_| expanded));
        let mut count = 0;
        for piece in pieces {
            match piece {
                Piece::Text(text) => {
                    let label = gtk::Label::new(Some(text));
                    label.add_css_class("dim-label");
                    self.flow.append(&label);
                }
                Piece::Person { label, address } => {
                    self.flow
                        .append(&person_widget(label, address, &self.source, sender));
                }
            }
            count += 1;
        }
        if !expanded && let Some(more) = self.more_button(line, sender) {
            self.flow.append(&more);
            count += 1;
        }
        self.flow.set_visible(count > 0);
    }

    /// The "+N more" button, when the core folded someone: the people are `folded`, so N is
    /// their number.
    fn more_button(
        self: &Rc<Self>,
        line: &Line,
        sender: &relm4::Sender<AppInput>,
    ) -> Option<gtk::Button> {
        let hidden = line
            .folded
            .iter()
            .filter(|piece| matches!(piece, Piece::Person { .. }))
            .count();
        if hidden == 0 {
            return None;
        }
        let count = i64::try_from(hidden).unwrap_or(i64::MAX);
        let button = gtk::Button::with_label(&l10n::reading_people_more(count));
        button.set_has_frame(false);
        button.add_css_class("link");
        button.add_css_class("reading-person");
        button.update_property(&[AccessibleProperty::Label(&l10n::a11y_people_more(count))]);
        let this = Rc::clone(self);
        let line = line.clone();
        let sender = sender.clone();
        button.connect_clicked(move |_| {
            this.expanded.set(true);
            this.rebuild(&line, &sender);
        });
        Some(button)
    }
}

/// One person: a menu button listing what the core offers for their address, or plain text when
/// it offers nothing.
fn person_widget(
    label: &str,
    address: &str,
    source: &ReadingSource,
    sender: &relm4::Sender<AppInput>,
) -> gtk::Widget {
    let actions = participant_actions(address.to_owned());
    if actions.is_empty() {
        let text = gtk::Label::new(Some(label));
        text.add_css_class("dim-label");
        return text.upcast();
    }
    person_button(label, address, actions, source, sender).upcast()
}

/// The menu button for one person.
fn person_button(
    label: &str,
    address: &str,
    actions: Vec<ParticipantAction>,
    source: &ReadingSource,
    sender: &relm4::Sender<AppInput>,
) -> gtk::MenuButton {
    let shown = label.trim_end_matches(',');
    let button = gtk::MenuButton::new();
    // A label as the child, not `set_label`, which adds a dropdown arrow beside it.
    button.set_child(Some(&gtk::Label::new(Some(label))));
    button.set_has_frame(false);
    button.add_css_class("dim-label");
    button.add_css_class("reading-person");
    button.update_property(&[AccessibleProperty::Label(&l10n::a11y_person_actions(shown))]);
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    menu.set_margin_top(6);
    menu.set_margin_bottom(6);
    menu.set_margin_start(6);
    menu.set_margin_end(6);
    let popover = gtk::Popover::new();
    for action in actions {
        let item = gtk::Button::with_label(match action {
            ParticipantAction::CopyAddress => l10n::action_copy_address(),
            ParticipantAction::NewMessage => l10n::action_new_message(),
        });
        item.add_css_class("flat");
        let address = address.to_owned();
        let input_sender = sender.clone();
        let source = source.clone();
        let menu_popover = popover.downgrade();
        item.connect_clicked(move |item| {
            if let Some(popover) = menu_popover.upgrade() {
                popover.popdown();
            }
            match action {
                ParticipantAction::CopyAddress => item.clipboard().set_text(&address),
                ParticipantAction::NewMessage => {
                    if let Some(prefill) = participant_new_message(address.clone()) {
                        input_sender.emit(AppInput::NewMessageTo {
                            source: source.clone(),
                            prefill: Box::new(prefill),
                        });
                    }
                }
            }
        });
        menu.append(&item);
    }
    popover.set_child(Some(&menu));
    button.set_popover(Some(&popover));
    open_on_context_request(&button);
    button
}

/// Right click and the Menu key (or Shift+F10) open the menu as a click does.
fn open_on_context_request(button: &gtk::MenuButton) {
    let click = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .build();
    let target = button.downgrade();
    click.connect_pressed(move |gesture, _, _, _| {
        if let Some(button) = target.upgrade() {
            button.popup();
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    button.add_controller(click);

    let shortcuts = gtk::ShortcutController::new();
    for trigger in ["Menu", "<Shift>F10"] {
        if let Some(trigger) = gtk::ShortcutTrigger::parse_string(trigger) {
            shortcuts.add_shortcut(gtk::Shortcut::new(
                Some(trigger),
                Some(gtk::CallbackAction::new(|widget, _| {
                    if let Some(button) = widget.downcast_ref::<gtk::MenuButton>() {
                        button.popup();
                    }
                    glib::Propagation::Stop
                })),
            ));
        }
    }
    button.add_controller(shortcuts);
}

#[cfg(test)]
#[path = "people_tests.rs"]
mod tests;

/// A person in the header is as tall and as padded as the text around it.
const CSS: &str = ".reading-person { padding: 0; min-height: 0; min-width: 0; }
.reading-person > * { padding: 0; min-height: 0; }
.reading-from .reading-person label { font-weight: 700; }
.reading-recipients .reading-person label { font-weight: 400; }";

fn install_styles() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    if let Some(display) = gdk::Display::default() {
        INSTALLED.call_once(|| {
            let provider = gtk::CssProvider::new();
            provider.load_from_string(CSS);
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        });
    }
}
