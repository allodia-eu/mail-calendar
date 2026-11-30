//! The keyboard's way through the message list: Up, Down, Home and End move the selection the
//! core holds, as a click on the row would (`docs/list-selection.md`, rule 1).
//!
//! The `GtkListView` moves its own highlight on these keys, which the model then never hears of:
//! the pane would go on showing the old message while Delete acted on it. So the keys are taken
//! before the list sees them, and the move is told to the model like a click, after which
//! [`super::mailbox_list::MessageList::sync_selection`] draws what the model decided.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;

use super::{
    AppInput,
    mailbox_entries::{Entry, Kind},
    mailbox_row::Row,
    selection::SelectMode,
};

/// Where a key takes the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Go {
    /// This many rows down (negative: up).
    Step(isize),
    First,
    Last,
}

/// The position the cursor lands on, or `None` when there is nowhere to go. The footer is never
/// landed on: it is no row to read or pick.
pub(super) fn landing(entries: &[Entry], from: Option<usize>, go: Go) -> Option<usize> {
    let rows = |entry: &Entry| !matches!(entry.kind, Kind::Footer(_));
    match go {
        Go::First => entries.iter().position(rows),
        Go::Last => entries.iter().rposition(rows),
        Go::Step(by) => {
            let last = isize::try_from(entries.len()).ok()? - 1;
            let mut at = match from {
                Some(from) => isize::try_from(from).ok()? + by,
                None if by > 0 => 0,
                None => last,
            };
            while (0..=last).contains(&at) {
                let position = usize::try_from(at).ok()?;
                if rows(&entries[position]) {
                    return Some(position);
                }
                at += by.signum();
            }
            None
        }
    }
}

/// The list as the keyboard sees it.
#[derive(Clone)]
pub(super) struct Cursor {
    view: gtk::ListView,
    selection: gtk::MultiSelection,
    held: Rc<RefCell<Vec<Entry>>>,
    owners: Rc<RefCell<Vec<usize>>>,
    loaded: Rc<std::cell::Cell<usize>>,
}

impl Cursor {
    pub(super) fn new(
        view: gtk::ListView,
        selection: gtk::MultiSelection,
        held: Rc<RefCell<Vec<Entry>>>,
        owners: Rc<RefCell<Vec<usize>>>,
        loaded: Rc<std::cell::Cell<usize>>,
    ) -> Self {
        Self {
            view,
            selection,
            held,
            owners,
            loaded,
        }
    }

    /// The position the keyboard focus is on, else the first row GTK holds selected.
    fn position(&self) -> Option<usize> {
        let focused = gtk::prelude::RootExt::focus(&self.view.root()?)
            .and_then(|widget| Row::of_item(&widget))
            .and_then(|row| row.position());
        focused.or_else(|| {
            let selected = self.selection.selection();
            (!selected.is_empty()).then(|| selected.minimum() as usize)
        })
    }

    /// Moves to where `go` leads, telling the model as a click would: the one row (a plain move)
    /// or the range from the anchor (with Shift). A plain move opens what it lands on, as the
    /// click's activation does. Returns whether there was somewhere to go.
    pub(super) fn go(&self, go: Go, extend: bool, sender: &relm4::Sender<AppInput>) -> bool {
        let (target, entry) = {
            let held = self.held.borrow();
            let Some(target) = landing(&held, self.position(), go) else {
                return false;
            };
            (target, held[target].clone())
        };
        self.view.scroll_to(
            u32::try_from(target).unwrap_or(u32::MAX),
            gtk::ListScrollFlags::FOCUS,
            None,
        );
        // A message listed inside an open conversation selects nothing of its own: the
        // conversation does.
        if !matches!(entry.kind, Kind::Member { .. }) {
            let owner = self.owners.borrow().get(target).copied();
            if let Some(index) = owner.filter(|owner| *owner < self.loaded.get()) {
                let mode = if extend {
                    SelectMode::Range
                } else {
                    SelectMode::Replace
                };
                sender.emit(AppInput::SelectRow { index, mode });
            }
        }
        if !extend && let Some(open) = entry.open_input() {
            sender.emit(open);
        }
        true
    }
}
