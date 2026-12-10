//! The suggestion list and the keys a recipient field answers ahead of its entry: the history's
//! chords, the list's Escape, Up, Down and Enter, and Enter over a typed address
//! (`docs/contacts.md` §4, "Suggestions answer the keyboard").

use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};
use mailcal_bindings::RecipientMatch;

use super::{
    super::{history, rows, tokens},
    Inner,
};
use crate::ui::mailbox;

/// The highlight after one press of Down (`step` 1) or Up (`step` -1) over `count` rows. Down from
/// none takes the first row and stops at the last; Up from the first clears it, back to the token
/// as typed.
pub(super) fn stepped(current: Option<i32>, step: i32, count: i32) -> Option<i32> {
    if count <= 0 {
        return None;
    }
    match current {
        None if step > 0 => Some(0),
        None => None,
        Some(index) if index + step < 0 => None,
        Some(index) => Some((index + step).min(count - 1)),
    }
}

impl Inner {
    /// Draws `matches`, starting on the row the core named, the one Return adds.
    pub(super) fn show_suggestions(
        self: &Rc<Self>,
        matches: &[RecipientMatch],
        highlighted: Option<u32>,
    ) {
        mailbox::clear(&self.list);
        let mut offered = Vec::with_capacity(matches.len());
        for found in matches {
            self.list.append(&rows::suggestion_row(found, self));
            offered.push(found.email.clone());
        }
        let show = tokens::should_show_suggestions(&self.text.borrow(), &offered);
        self.offered.replace(offered);
        let start = highlighted
            .and_then(|index| i32::try_from(index).ok())
            .and_then(|index| self.list.row_at_index(index));
        self.list.select_row(start.as_ref());
        // `root()` is `None` once the composer's tree has been taken down. Raising a popover from
        // a detached widget is not a no-op; GTK asks GDK for a popup surface whose parent has
        // none, and the process dies on the assertion.
        if !show || self.entry.root().is_none() {
            self.popover.popdown();
            return;
        }
        // Sized to the entry rather than to its longest address, which would hang a wide list off
        // the edge of a narrow composer pane.
        let width = self.entry.width();
        if width > 0 {
            self.popover.set_size_request(width, -1);
        }
        self.popover.popup();
    }

    /// Lands a Return that waited for the answer to `generation`: the highlighted row, or the
    /// token as typed. A keystroke since has moved the generation on, and cancelled it.
    pub(super) fn answer_waiting_return(self: &Rc<Self>, generation: u64) {
        if self.return_waiting.take() != Some(generation) {
            return;
        }
        match self.list.selected_row() {
            Some(row) => self.accept(row.index()),
            // The Return the owner would have had, had it not waited.
            None if self.owner_activates.get() => self.entry.emit_activate(),
            None => {
                self.finish_typed();
            }
        }
    }

    pub(super) fn hide_suggestions(&self) {
        self.offered.replace(Vec::new());
        self.popover.popdown();
    }

    pub(super) fn key_pressed(
        self: &Rc<Self>,
        key: gdk::Key,
        keycode: u32,
        state: gdk::ModifierType,
    ) -> glib::Propagation {
        let named = history::chord_key(&self.entry.display(), key, keycode);
        if let Some(step) = history::chord(named, state) {
            self.step(step);
            return glib::Propagation::Stop;
        }
        // A key that confirms or leaves an input method's composition is the input method's.
        if self.composing.get() {
            return glib::Propagation::Proceed;
        }
        let enter = matches!(key, gdk::Key::Return | gdk::Key::KP_Enter);
        if self.popover.is_visible() {
            match key {
                // An overlay with no keyboard way out is a trap, and the composer binds Escape to
                // nothing else; it is a pane, not a dialog.
                gdk::Key::Escape => {
                    self.popover.popdown();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Down => return self.step_selection(1),
                gdk::Key::Up => return self.step_selection(-1),
                // The list on screen answers an earlier token: wait for the current one's.
                _ if enter && self.answered.get() != self.generation.get() => {
                    self.return_waiting.set(Some(self.generation.get()));
                    return glib::Propagation::Stop;
                }
                _ if enter => {
                    if let Some(row) = self.list.selected_row() {
                        self.accept(row.index());
                        return glib::Propagation::Stop;
                    }
                }
                _ => {}
            }
        }
        // Nothing picked, so Enter finishes what is typed, or is the owner's.
        if enter && !self.owner_activates.get() && self.finish_typed() {
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    }

    fn step_selection(&self, step: i32) -> glib::Propagation {
        let count = i32::try_from(self.offered.borrow().len()).unwrap_or(0);
        if count == 0 {
            return glib::Propagation::Proceed;
        }
        let current = self.list.selected_row().map(|row| row.index());
        let next = stepped(current, step, count).and_then(|index| self.list.row_at_index(index));
        self.list.select_row(next.as_ref());
        if let (Some(row), Some(adjustment)) = (next, self.list.adjustment())
            && let Some(bounds) = row.compute_bounds(&self.list)
        {
            let top = f64::from(bounds.y());
            adjustment.clamp_page(top, top + f64::from(bounds.height()));
        }
        glib::Propagation::Stop
    }
}
