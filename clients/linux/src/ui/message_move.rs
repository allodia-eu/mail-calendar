//! The rows a mail row's menu and the command bar act on (`docs/list-selection.md`, rule 12).
//!
//! The list keeps a row's widget while its rendering is unchanged, so a row outlives the selection
//! it was built against. Its menu therefore reads the selection when it opens, from the
//! [`MoveContext`] every render leaves behind. Which folders Move offers is the core's
//! (`move_submenu`).

use std::{cell::RefCell, rc::Rc};

use mailcal_bindings::SelectedRow;

use super::AppModel;

/// What a row's menu needs to know about the rest of the list when it opens.
#[derive(Clone, Debug, Default)]
pub(crate) struct MoveContext {
    /// The selected rows, which a menu opened on one of them acts on.
    selected: Vec<SelectedRow>,
}

impl MoveContext {
    pub(crate) fn new(selected: Vec<SelectedRow>) -> Self {
        Self { selected }
    }

    /// The rows selected when this was taken.
    pub(crate) fn selected(&self) -> &[SelectedRow] {
        &self.selected
    }

    /// The rows a menu opened on `row` acts on: the selection when `row` is one of the selected
    /// rows, and `row` alone otherwise.
    pub(crate) fn rows_for(&self, row: &SelectedRow) -> Vec<SelectedRow> {
        if self.selected.contains(row) {
            self.selected.clone()
        } else {
            vec![row.clone()]
        }
    }
}

/// The context the list's rows share, replaced on every render.
pub(crate) type SharedMoveContext = Rc<RefCell<MoveContext>>;

impl AppModel {
    pub(super) fn move_context(&self) -> MoveContext {
        MoveContext::new(self.selection.selected_rows())
    }
}

#[cfg(test)]
#[path = "message_move_tests.rs"]
mod tests;
