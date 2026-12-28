//! A mail list as a window of rows, and what turns one window into the next.
//!
//! A host that holds a [`Window`] needs only the [`Changes`] to have the next one. Rows are told
//! apart by what they are of (a message or a conversation of an account), so a row that moves is
//! removed and inserted, and one that stays with other contents is replaced where it is.

use std::collections::HashMap;

use mailcal_rules::SnapshotRow;

/// The rows a list shows, at one revision of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Window {
    /// Which state of the list these are the rows of.
    pub revision: u64,
    /// The rows, in the order the list shows them.
    pub rows: Vec<SnapshotRow>,
}

impl Window {
    /// What turns this window into `next`.
    #[must_use]
    pub fn changes_to(&self, next: &Self) -> Changes {
        Changes {
            base: self.revision,
            revision: next.revision,
            ops: row_ops(&self.rows, &next.rows),
        }
    }
}

/// What turns the window at one revision into the window at another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// The revision of the window these apply to, and to no other.
    pub base: u64,
    /// The revision of the window they make.
    pub revision: u64,
    /// The changes, applied one after another.
    pub ops: Vec<RowOp>,
}

/// One change to a list of rows. Its position counts in the list as the ops before it left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowOp {
    /// Takes the row at `at` away.
    Remove {
        /// The row's position.
        at: usize,
    },
    /// Puts `row` at `at`, before the row that is there.
    Insert {
        /// The position the row gets.
        at: usize,
        /// The new row.
        row: SnapshotRow,
    },
    /// Puts `row` in the place of the row at `at`.
    Replace {
        /// The row's position.
        at: usize,
        /// The row as it is now.
        row: SnapshotRow,
    },
}

/// The ops that turn `before` into `after`, applied in order: removals from the bottom up, then
/// insertions and replacements from the top down.
///
/// As many rows as possible stay where they are, so a conversation that moves up costs one removal
/// and one insertion however many rows it passes.
#[must_use]
pub fn row_ops(before: &[SnapshotRow], after: &[SnapshotRow]) -> Vec<RowOp> {
    let mut held: HashMap<_, _> = before.iter().map(identity).zip(0..).collect();
    // Taken out as it is matched: a row listed twice is then matched once and inserted once.
    let sources: Vec<Option<usize>> = after
        .iter()
        .map(|row| held.remove(&identity(row)))
        .collect();
    let stays = longest_rising(&sources);

    let mut kept = vec![false; before.len()];
    for (source, _) in sources.iter().zip(&stays).filter(|(_, stays)| **stays) {
        kept[source.expect("a row that stays was held")] = true;
    }
    let mut ops: Vec<RowOp> = (0..before.len())
        .rev()
        .filter(|at| !kept[*at])
        .map(|at| RowOp::Remove { at })
        .collect();
    for (at, row) in after.iter().enumerate() {
        match sources[at].filter(|_| stays[at]) {
            Some(source) if before[source] == *row => {}
            Some(_) => ops.push(RowOp::Replace {
                at,
                row: row.clone(),
            }),
            None => ops.push(RowOp::Insert {
                at,
                row: row.clone(),
            }),
        }
    }
    ops
}

/// What a row is of: its account, whether it is a conversation, and the key of either.
fn identity(row: &SnapshotRow) -> (&str, bool, &str) {
    match row {
        SnapshotRow::Flat(row) => (&row.account, false, &row.key),
        SnapshotRow::Thread(row) => (&row.account, true, &row.thread_id),
    }
}

/// Which of `sources` belong to one longest rising run of them, `None` never.
fn longest_rising(sources: &[Option<usize>]) -> Vec<bool> {
    // `ends[n]` is where the run of `n + 1` with the lowest last value ends.
    let mut ends: Vec<usize> = Vec::new();
    let mut previous = vec![None; sources.len()];
    for (at, source) in sources.iter().enumerate() {
        if source.is_none() {
            continue;
        }
        let length = ends.partition_point(|end| sources[*end] < *source);
        previous[at] = length.checked_sub(1).map(|shorter| ends[shorter]);
        if length == ends.len() {
            ends.push(at);
        } else {
            ends[length] = at;
        }
    }
    let mut rising = vec![false; sources.len()];
    let mut next = ends.last().copied();
    while let Some(at) = next {
        rising[at] = true;
        next = previous[at];
    }
    rising
}

#[cfg(test)]
#[path = "list_changes_tests.rs"]
mod tests;
