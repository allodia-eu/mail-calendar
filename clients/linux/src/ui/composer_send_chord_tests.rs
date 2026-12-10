//! The send chord. The GTK half is called from the crate's single `gtk::init` test (see
//! [`super::super::mailbox::tests`]).

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use gtk::gdk;

use super::{install, is_send_chord, tooltip};

const NONE: gdk::ModifierType = gdk::ModifierType::empty();
const CTRL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;
const SHIFT: gdk::ModifierType = gdk::ModifierType::SHIFT_MASK;
const ALT: gdk::ModifierType = gdk::ModifierType::ALT_MASK;

#[test]
fn ctrl_enter_sends() {
    assert!(is_send_chord(gdk::Key::Return, CTRL));
    assert!(is_send_chord(gdk::Key::KP_Enter, CTRL));
}

#[test]
fn another_chord_is_not_a_send() {
    assert!(!is_send_chord(gdk::Key::Return, NONE));
    assert!(!is_send_chord(gdk::Key::Return, CTRL | SHIFT));
    assert!(!is_send_chord(gdk::Key::Return, CTRL | ALT));
    assert!(!is_send_chord(gdk::Key::v, CTRL));
}

/// Presses `key` as the root's capture controller sees it; whether it was taken.
fn press(root: &gtk::Box, key: gdk::Key, state: gdk::ModifierType) -> bool {
    let controllers = root.observe_controllers();
    let keys = (0..controllers.n_items())
        .filter_map(|index| controllers.item(index))
        .find_map(|item| item.downcast::<gtk::EventControllerKey>().ok())
        .expect("the composer answers the send chord");
    assert_eq!(keys.propagation_phase(), gtk::PropagationPhase::Capture);
    keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &state])
}

/// The chord presses Send once, never while Send is refused, and never a second time while the
/// send it started is under way (the button greys itself, as the real handler does).
pub(crate) fn the_chord_goes_through_the_send_button() {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let send = gtk::Button::with_label("Send");
    let presses = Rc::new(Cell::new(0));
    let counted = Rc::clone(&presses);
    send.connect_clicked(move |button| {
        counted.set(counted.get() + 1);
        button.set_sensitive(false);
    });
    install(&root, &send);
    assert_eq!(send.tooltip_text().as_deref(), Some(tooltip().as_str()));
    assert!(tooltip().contains(crate::l10n::shortcut_send_windows_linux()));

    send.set_sensitive(false);
    assert!(press(&root, gdk::Key::Return, CTRL));
    assert_eq!(presses.get(), 0, "a refused Send is not sent by the key");

    send.set_sensitive(true);
    assert!(press(&root, gdk::Key::Return, CTRL));
    assert_eq!(presses.get(), 1);
    assert!(press(&root, gdk::Key::Return, CTRL));
    assert_eq!(presses.get(), 1, "a second press finds the send under way");

    send.set_sensitive(true);
    assert!(!press(&root, gdk::Key::Return, NONE));
    assert_eq!(presses.get(), 1, "a plain Enter is typing");
}
