//! The mailbox list the model holds, numbered as the core publishes it.
//!
//! Where the core offers its list feed, the rows and the folder pane in it are the feed's
//! (`docs/list-feed.md`), so everything that reads the list reads the rows on screen and none of
//! it asks which way they came.

use std::{cell::Cell, mem, ops::Deref};

use mailcal_bindings::{
    Intent, ListFeedPane, ListFeedSeen, ListFeedUpdate, ListOp, ListUpdate, MailboxListSnapshot,
    SnapshotRow,
};

/// The mailbox list the core last published, and how many it has published before it, so a view
/// can tell a new list from the one it already answered for without comparing the two.
///
/// Read through `Deref` and replaced only through [`Self::replace`] and [`Self::take_in`], so no
/// path can swap the list and leave the number behind.
pub(crate) struct HeldSnapshot {
    snapshot: MailboxListSnapshot,
    generation: u64,
    seen: ListFeedSeen,
    /// The rows the core published, kept for when the list on screen is not fed. `Some` while the
    /// snapshot holds the feed's.
    published: Option<Listed>,
    /// Whether the snapshot holds the feed's pane.
    pane_fed: bool,
    /// The person opened a list, and its rows have not come.
    opening: Cell<bool>,
    /// How many lists the feed has opened: each starts at its top.
    opened: u64,
}

/// The rows of a list, and what says how many more there are.
struct Listed {
    rows: Vec<SnapshotRow>,
    total: u64,
    total_is_exact: bool,
}

impl Listed {
    fn swap(&mut self, snapshot: &mut MailboxListSnapshot) {
        mem::swap(&mut self.rows, &mut snapshot.rows);
        mem::swap(&mut self.total, &mut snapshot.total);
        mem::swap(&mut self.total_is_exact, &mut snapshot.total_is_exact);
    }
}

impl HeldSnapshot {
    pub(crate) fn new(snapshot: MailboxListSnapshot) -> Self {
        Self {
            snapshot,
            generation: 0,
            seen: ListFeedSeen::default(),
            published: None,
            pane_fed: false,
            opening: Cell::new(false),
            opened: 0,
        }
    }

    pub(crate) fn replace(&mut self, mut next: MailboxListSnapshot) {
        if let Some(published) = &mut self.published {
            published.swap(&mut self.snapshot);
            published.swap(&mut next);
        }
        // An account that was added or removed is in the snapshot first: the pane held then
        // describes other accounts, and the feed's next one is on its way.
        self.pane_fed &= next.accounts.iter().map(|account| &account.id).eq(self
            .snapshot
            .accounts
            .iter()
            .map(|account| &account.id));
        if self.pane_fed {
            mem::swap(&mut next.accounts, &mut self.snapshot.accounts);
            mem::swap(
                &mut next.account_folders,
                &mut self.snapshot.account_folders,
            );
            next.unified_expanded = self.snapshot.unified_expanded;
            next.unified_unread = self.snapshot.unified_unread;
        }
        self.snapshot = next;
        self.generation += 1;
    }

    /// Takes in what the feed answered.
    pub(crate) fn take_in(&mut self, update: ListFeedUpdate) {
        match update.list {
            None => {}
            Some(ListUpdate::Elsewhere { revision }) => {
                self.seen.list = Some(revision);
                if let Some(mut published) = self.published.take() {
                    published.swap(&mut self.snapshot);
                }
            }
            Some(ListUpdate::Window { revision, rows }) => {
                self.seen.list = Some(revision);
                let first = self.published.is_none();
                if self.opening.take() || first {
                    self.opened += 1;
                }
                let held = mem::replace(&mut self.snapshot.rows, rows);
                self.published.get_or_insert(Listed {
                    rows: held,
                    total: self.snapshot.total,
                    total_is_exact: self.snapshot.total_is_exact,
                });
            }
            Some(ListUpdate::Changes { base, .. }) if self.fed_revision() != Some(base) => {
                self.seen.list = None;
            }
            Some(ListUpdate::Changes { revision, ops, .. }) => {
                self.seen.list = Some(revision);
                for op in ops {
                    apply(&mut self.snapshot.rows, op);
                }
            }
        }
        if self.published.is_some() {
            // The feed says whether rows follow, never how many: only a list held to its end is
            // counted.
            self.snapshot.total = self.snapshot.rows.len() as u64 + u64::from(update.more);
            self.snapshot.total_is_exact = !update.more;
        }
        if let Some(pane) = update.pane {
            self.take_in_pane(pane);
        }
        self.generation += 1;
    }

    fn take_in_pane(&mut self, pane: ListFeedPane) {
        self.seen.pane = Some(pane.revision);
        self.pane_fed = true;
        self.snapshot.accounts = pane.accounts;
        self.snapshot.account_folders = pane.account_folders;
        self.snapshot.unified_expanded = pane.unified_expanded;
        self.snapshot.unified_unread = pane.unified_unread;
    }

    /// Notes an intent that opens another list, or the same one again, at its top.
    pub(crate) fn dispatched(&self, intent: &Intent) {
        if matches!(
            intent,
            Intent::SelectAccount { .. } | Intent::SelectFolder { .. } | Intent::SetViewMode { .. }
        ) {
            self.opening.set(true);
        }
    }

    /// What the feed is told is held.
    pub(crate) fn seen(&self) -> ListFeedSeen {
        self.seen
    }

    /// Which of the feed's lists is on screen, or `None` when the core's own is.
    pub(crate) fn fed_list(&self) -> Option<u64> {
        self.published.is_some().then_some(self.opened)
    }

    /// The revision of the fed rows on screen: each one answers a request for more rows.
    pub(crate) fn fed_revision(&self) -> Option<u64> {
        self.seen.list.filter(|_| self.published.is_some())
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
}

/// Positions count in the rows as the change before left them.
fn apply(rows: &mut Vec<SnapshotRow>, op: ListOp) {
    match op {
        ListOp::Remove { at } => drop(rows.remove(at as usize)),
        ListOp::Insert { at, row } => rows.insert(at as usize, row),
        ListOp::Replace { at, row } => rows[at as usize] = row,
    }
}

impl Deref for HeldSnapshot {
    type Target = MailboxListSnapshot;

    fn deref(&self) -> &MailboxListSnapshot {
        &self.snapshot
    }
}

#[cfg(test)]
#[path = "mailbox_snapshot_tests.rs"]
mod tests;
