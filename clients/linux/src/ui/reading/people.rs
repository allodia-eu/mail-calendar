//! The people in the reading header: who sent a message and who received it, each a target of
//! the menu the core defines (`../../../docs/reading-actions.md`, "People in the header").
//!
//! A person is a flat menu button, so the keyboard reaches it with Tab and opens it with Enter or
//! Space, a screen reader names it "Actions for <person>", and a right click or the Menu key
//! opens it as well.

use std::cell::RefCell;

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, gdk, glib};
use mailcal_bindings::{
    MailPerson, ReadingSnapshot,
    participant::{ParticipantAction, participant_actions, participant_new_message},
};

use super::AppInput;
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

/// The To, Cc and Bcc lines, each only when it names someone; every person is a separate piece,
/// followed by a comma except the last.
pub(super) fn recipient_lines(reading: &ReadingSnapshot) -> Vec<Vec<Piece>> {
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
        line
    })
    .collect()
}

/// A wrapping line of [`Piece`]s, rebuilt only when they change so an open menu is not torn down
/// by a render that changed something else.
pub(super) struct PeopleLine {
    flow: gtk::FlowBox,
    shown: RefCell<Vec<Piece>>,
}

impl PeopleLine {
    pub(super) fn new() -> Self {
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(false);
        flow.set_max_children_per_line(64);
        flow.set_column_spacing(4);
        flow.set_row_spacing(0);
        flow.set_halign(gtk::Align::Start);
        flow.set_visible(false);
        Self {
            flow,
            shown: RefCell::new(Vec::new()),
        }
    }

    pub(super) fn widget(&self) -> &gtk::FlowBox {
        &self.flow
    }

    pub(super) fn set(&self, pieces: &[Piece], sender: &relm4::Sender<AppInput>) {
        if self.shown.borrow().as_slice() == pieces {
            return;
        }
        while let Some(child) = self.flow.first_child() {
            self.flow.remove(&child);
        }
        for (index, piece) in pieces.iter().enumerate() {
            match piece {
                Piece::Text(text) => {
                    let label = gtk::Label::new(Some(text));
                    label.add_css_class("dim-label");
                    self.flow.append(&label);
                }
                Piece::Person { label, address } => {
                    self.flow.append(&person_button(label, address, sender));
                }
            }
            // The wrapper takes a focus stop of its own that does nothing.
            if let Some(child) = self.flow.child_at_index(i32::try_from(index).unwrap_or(0)) {
                child.set_focusable(false);
            }
        }
        self.flow.set_visible(!pieces.is_empty());
        *self.shown.borrow_mut() = pieces.to_vec();
    }
}

/// The menu button for one person, listing what the core offers for their address.
fn person_button(label: &str, address: &str, sender: &relm4::Sender<AppInput>) -> gtk::MenuButton {
    let shown = label.trim_end_matches(',');
    let button = gtk::MenuButton::new();
    button.set_label(label);
    button.set_has_frame(false);
    button.add_css_class("dim-label");
    button.update_property(&[AccessibleProperty::Label(&l10n::a11y_person_actions(shown))]);
    let actions = participant_actions(address.to_owned());
    if actions.is_empty() {
        button.set_sensitive(false);
        return button;
    }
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
        let menu_popover = popover.downgrade();
        item.connect_clicked(move |item| {
            if let Some(popover) = menu_popover.upgrade() {
                popover.popdown();
            }
            match action {
                ParticipantAction::CopyAddress => item.clipboard().set_text(&address),
                ParticipantAction::NewMessage => {
                    if let Some(prefill) = participant_new_message(address.clone()) {
                        input_sender.emit(AppInput::OpenMailto(Box::new(prefill)));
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
