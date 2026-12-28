//! The FFI records of a mail list held as a window of rows and the changes to it.

use mailcal_viewmodel::{Changes as AppChanges, RowOp as AppRowOp, Window as AppWindow};

use crate::SnapshotRow;

/// The rows a mail list shows, at one revision of it.
#[derive(Clone, uniffi::Record)]
pub struct ListWindow {
    /// Which state of the list these are the rows of.
    pub revision: u64,
    /// The rows, in the order the list shows them.
    pub rows: Vec<SnapshotRow>,
}

/// What turns the window at revision `base` into the one at `revision`.
#[derive(Clone, uniffi::Record)]
pub struct ListChanges {
    /// The revision of the window these apply to, and to no other.
    pub base: u64,
    /// The revision of the window they make.
    pub revision: u64,
    /// The changes, applied one after another.
    pub ops: Vec<ListOp>,
}

/// One change to the rows a host holds. Its position counts in the list as the ops before it left
/// it.
#[derive(Clone, uniffi::Enum)]
pub enum ListOp {
    /// Takes the row at `at` away.
    Remove {
        /// The row's position.
        at: u32,
    },
    /// Puts `row` at `at`, before the row that is there.
    Insert {
        /// The position the row gets.
        at: u32,
        /// The new row.
        row: SnapshotRow,
    },
    /// Puts `row` in the place of the row at `at`.
    Replace {
        /// The row's position.
        at: u32,
        /// The row as it is now.
        row: SnapshotRow,
    },
}

impl From<AppWindow> for ListWindow {
    fn from(window: AppWindow) -> Self {
        Self {
            revision: window.revision,
            rows: window.rows.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<AppChanges> for ListChanges {
    fn from(changes: AppChanges) -> Self {
        Self {
            base: changes.base,
            revision: changes.revision,
            ops: changes.ops.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<AppRowOp> for ListOp {
    fn from(op: AppRowOp) -> Self {
        let position = |at| u32::try_from(at).expect("a list shorter than 2^32 rows");
        match op {
            AppRowOp::Remove { at } => Self::Remove { at: position(at) },
            AppRowOp::Insert { at, row } => Self::Insert {
                at: position(at),
                row: row.into(),
            },
            AppRowOp::Replace { at, row } => Self::Replace {
                at: position(at),
                row: row.into(),
            },
        }
    }
}
