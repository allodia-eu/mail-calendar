//! Ctrl+Enter sends from the composer (`docs/sending.md` rule 7).
//!
//! The chord goes through the Send button, so it is refused while Send is insensitive and a press
//! during a send finds the button held (its handler greys it before anything is read).
//!
//! ⚠️ **The controller goes on the composer's root, in the capture phase.** The message body is a
//! WebKit view, whose own key controllers sit on the view and would take Enter first; an
//! ancestor's capture controller is ahead of them all (the trap `editor_paste` is written
//! around). It also sees the chord in the recipient and subject fields, so one controller covers
//! every field and the page needs no forwarding of its own.

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::l10n;

/// The Send button's tooltip, naming the shortcut.
pub(super) fn tooltip() -> String {
    l10n::action_send_with_shortcut(l10n::shortcut_send_windows_linux())
}

/// Whether this keystroke is the send chord. Shift and Alt make it another chord (Ctrl+Alt is
/// AltGr on many layouts), and the keypad's Enter counts as Enter.
fn is_send_chord(key: gdk::Key, state: gdk::ModifierType) -> bool {
    state.contains(gdk::ModifierType::CONTROL_MASK)
        && !state.intersects(gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK)
        && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter)
}

/// Makes Ctrl+Enter anywhere under `root` press `send`, and names the key in its tooltip.
pub(super) fn install(root: &impl IsA<gtk::Widget>, send: &gtk::Button) {
    send.set_tooltip_text(Some(&tooltip()));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    // Weak: the root owns the controller and the header bar owns the button.
    let send = send.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        if !is_send_chord(key, state) {
            return glib::Propagation::Proceed;
        }
        // Taken even when Send is refused, so the key never inserts a line in the body while the
        // button would have said no.
        if let Some(send) = send.upgrade()
            && send.is_sensitive()
        {
            send.emit_clicked();
        }
        glib::Propagation::Stop
    });
    root.as_ref().add_controller(keys);
}

#[cfg(test)]
#[path = "composer_send_chord_tests.rs"]
pub(crate) mod tests;
