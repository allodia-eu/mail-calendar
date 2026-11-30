//! What the message list does with a click and a keystroke while rows are being selected, and how
//! the model's selection is drawn back onto the `GtkListView`.
//!
//! Split from [`super::shell`] to keep each file under the 500-line limit. It is here rather than
//! beside the bar because none of it is the bar: it is the list's own input, and the one place
//! that decides what a modified click means.

use adw::prelude::*;

use super::{
    AppInput, AppModel,
    mailbox_cursor::Go,
    mailbox_list::{MessageList, owner_of},
    mailbox_row::Row,
    selection::SelectMode,
};

/// Reads Ctrl- and Shift-clicks on the message list, which the model owns the meaning of.
///
/// With single-click activation on, which is what opens a message with one click, a Ctrl-click
/// would select and *activate*, so it would open the row it was meant to add. Claiming the
/// sequence in the capture phase stops the list running at all. A plain click is left to it,
/// having first told the model to start a fresh selection, so clicking a row still opens it.
///
/// A press on a button inside a row is the button's, not a click on the row: opening a row's menu
/// leaves the selection as it was, so the menu over a selected row reaches the whole selection
/// (`docs/list-selection.md`, rule 12).
pub(super) fn selection_gesture(list: &MessageList, sender: &relm4::Sender<AppInput>) {
    let click = gtk::GestureClick::new();
    // The primary button only. A `GestureClick` listens to every button by default, so a
    // right-click aimed at a row's menu, or a stray middle-click, would otherwise arrive here as a
    // plain click and collapse a selection the user had just built.
    click.set_button(gtk::gdk::BUTTON_PRIMARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let input = sender.clone();
    let view = list.widget().clone();
    let (owners, loaded) = (list.owners().clone(), list.loaded().clone());
    let cursor = list.cursor();
    click.connect_pressed(move |gesture, _, x, y| {
        let Some(picked) = view.pick(x, y, gtk::PickFlags::DEFAULT) else {
            return;
        };
        // A message inside an open conversation selects the conversation it is listed in.
        let Some(index) = owner_of(&owners, &loaded, &picked) else {
            return;
        };
        if pressed_on_control(&view, &picked) {
            return;
        }
        let state = gesture.current_event_state();
        let mode = if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
            SelectMode::Range
        } else if state.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
            SelectMode::Toggle
        } else {
            SelectMode::Replace
        };
        // The keyboard goes on from the row clicked, and a move still waiting to open its row
        // does not, whatever the click was.
        cursor.chose(row_position(&picked));
        input.emit(AppInput::SelectRow { index, mode });
        if mode != SelectMode::Replace {
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    list.widget().add_controller(click);
}

/// The position of the row under `widget`.
fn row_position(widget: &gtk::Widget) -> Option<usize> {
    Row::containing(widget)?.position()
}

/// Whether `picked`, the widget a press landed on inside `list`, is a button.
pub(super) fn pressed_on_control(list: &gtk::ListView, picked: &gtk::Widget) -> bool {
    let mut widget = Some(picked.clone());
    while let Some(current) = widget {
        if current == *list.upcast_ref::<gtk::Widget>() {
            return false;
        }
        if current.is::<gtk::Button>() {
            return true;
        }
        widget = current.parent();
    }
    false
}

/// The message list's keys: Delete (and Backspace) as the bar's Delete, Escape to clear, Ctrl+A
/// to select what is loaded.
///
/// Bound on the list rather than app-wide, and in the capture phase so the list's own Ctrl+A
/// binding does not select rows the model then has to correct. Nothing here reaches a focused
/// search field or composer, which is the whole reason for the scope
/// (`docs/list-selection.md`, rule 9).
pub(super) fn selection_keys(messages: &MessageList, sender: &relm4::Sender<AppInput>) {
    let cursor = messages.cursor();
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let input = sender.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
        let go = match key {
            gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up => Some(Go::Step(-1)),
            gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down => Some(Go::Step(1)),
            gtk::gdk::Key::Home | gtk::gdk::Key::KP_Home => Some(Go::First),
            gtk::gdk::Key::End | gtk::gdk::Key::KP_End => Some(Go::Last),
            gtk::gdk::Key::Page_Up | gtk::gdk::Key::KP_Page_Up => Some(Go::Step(-cursor.page())),
            gtk::gdk::Key::Page_Down | gtk::gdk::Key::KP_Page_Down => Some(Go::Step(cursor.page())),
            _ => None,
        };
        let held = gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::ALT_MASK;
        if let Some(go) = go
            && !state.intersects(held)
        {
            // Taken even with nowhere to go, so the list does not move its own highlight.
            cursor.go(
                go,
                state.contains(gtk::gdk::ModifierType::SHIFT_MASK),
                &input,
            );
            return gtk::glib::Propagation::Stop;
        }
        let message = match key {
            gtk::gdk::Key::Delete | gtk::gdk::Key::BackSpace => Some(AppInput::DeleteSelection),
            gtk::gdk::Key::Escape => Some(AppInput::ClearSelection),
            gtk::gdk::Key::a | gtk::gdk::Key::A
                if state.contains(gtk::gdk::ModifierType::CONTROL_MASK) =>
            {
                Some(AppInput::SelectAllRows)
            }
            _ => None,
        };
        match message {
            Some(message) => {
                input.emit(message);
                gtk::glib::Propagation::Stop
            }
            None => gtk::glib::Propagation::Proceed,
        }
    });
    messages.widget().add_controller(keys);
}

/// Draws the model's selection onto the list. Which conversations are open is not drawn here:
/// the list is built from the model's record of them, so it cannot disagree.
pub(super) fn sync_list(messages: &MessageList, model: &AppModel) {
    messages.sync_selection(model);
}
