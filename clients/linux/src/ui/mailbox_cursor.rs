//! The keyboard's way through the message list: Up, Down, Home and End move the selection the
//! core holds, as a click on the row would (`docs/list-selection.md`, rule 1).
//!
//! The `GtkListView` moves its own highlight on these keys, which the model then never hears of:
//! the pane would go on showing the old message while Delete acted on it. So the keys are taken
//! before the list sees them, and the move is told to the model like a click, after which
//! [`super::mailbox_list::MessageList::sync_selection`] draws what the model decided.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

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
            let at = match from {
                Some(from) => (isize::try_from(from).ok()? + by).clamp(0, last),
                None if by > 0 => 0,
                None => last,
            };
            let mut at = at;
            // A step past either end lands on the row at that end, never on the footer.
            while (0..=last).contains(&at) && !rows(&entries[usize::try_from(at).ok()?]) {
                at -= by.signum();
            }
            let position = usize::try_from(at).ok().filter(|_| at >= 0)?;
            (Some(position) != from && rows(&entries[position])).then_some(position)
        }
    }
}

/// How long a held key waits on a row before it opens.
const OPEN_AFTER: std::time::Duration = std::time::Duration::from_millis(150);

/// The list as the keyboard sees it.
#[derive(Clone)]
pub(super) struct Cursor {
    view: gtk::ListView,
    selection: gtk::MultiSelection,
    held: Rc<RefCell<Vec<Entry>>>,
    owners: Rc<RefCell<Vec<usize>>>,
    loaded: Rc<Cell<usize>>,
    /// Where the last key move landed. Focus follows it only once the row has a widget, so a
    /// fast repeat reads this instead.
    lead: Rc<Cell<Option<usize>>>,
    /// The open a key move has promised and not yet made.
    pending: Rc<RefCell<Option<gtk::glib::SourceId>>>,
}

impl Cursor {
    pub(super) fn new(
        view: gtk::ListView,
        selection: gtk::MultiSelection,
        held: Rc<RefCell<Vec<Entry>>>,
        owners: Rc<RefCell<Vec<usize>>>,
        loaded: Rc<Cell<usize>>,
        lead: Rc<Cell<Option<usize>>>,
    ) -> Self {
        Self {
            view,
            selection,
            held,
            owners,
            loaded,
            lead,
            pending: Rc::default(),
        }
    }

    /// A click or Enter has chosen a row: the keyboard continues from `position`, and a move
    /// still waiting to open its row does not.
    pub(super) fn chose(&self, position: Option<usize>) {
        self.lead.set(position);
        self.cancel_open();
    }

    fn cancel_open(&self) {
        if let Some(source) = self.pending.borrow_mut().take() {
            source.remove();
        }
    }

    /// The position the next move starts from.
    fn position(&self) -> Option<usize> {
        self.lead.get().or_else(|| {
            let focused = gtk::prelude::RootExt::focus(&self.view.root()?)
                .and_then(|widget| Row::of_item(&widget))
                .and_then(|row| row.position());
            focused.or_else(|| {
                let selected = self.selection.selection();
                (!selected.is_empty()).then(|| selected.minimum() as usize)
            })
        })
    }

    /// How many rows a page is: what the view shows, less one so the row it ends on stays in view.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "pixels are whole here, and a list's height is far inside `i64`"
    )]
    pub(super) fn page(&self) -> isize {
        let rows = i64::try_from(self.held.borrow().len().max(1)).unwrap_or(1);
        let Some(adjustment) = self.view.vadjustment() else {
            return 1;
        };
        let (page, upper) = (
            adjustment.page_size().round() as i64,
            adjustment.upper().round() as i64,
        );
        let row_height = (upper / rows).max(1);
        isize::try_from(page / row_height - 1).unwrap_or(1).max(1)
    }

    /// Moves to where `go` leads, telling the model as a click would: the one row (a plain move)
    /// or the range from the anchor (with Shift). A plain move opens what it lands on once the
    /// key has rested for a moment, as the click's activation does at once: a held key walks the
    /// list without opening every message it passes. Returns whether there was somewhere to go.
    pub(super) fn go(&self, go: Go, extend: bool, sender: &relm4::Sender<AppInput>) -> bool {
        let (target, entry) = {
            let held = self.held.borrow();
            let Some(target) = landing(&held, self.position(), go) else {
                return false;
            };
            (target, held[target].clone())
        };
        self.lead.set(Some(target));
        self.cancel_open();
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
            let (sender, pending) = (sender.clone(), Rc::clone(&self.pending));
            let source = gtk::glib::timeout_add_local_once(OPEN_AFTER, move || {
                pending.borrow_mut().take();
                sender.emit(open);
            });
            self.pending.replace(Some(source));
        }
        true
    }
}
