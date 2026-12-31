//! What a host is handed: a window first, then the changes to it.

use mailcal_rules::SnapshotRow;
use mailcal_viewmodel::{Changes, Window, row_ops};

use super::pane::FolderPane;
use crate::snapshot::Asked;

/// The newest revisions a host holds, `None` for what it holds nothing of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Seen {
    /// The list's.
    pub list: Option<u64>,
    /// The folder pane's.
    pub pane: Option<u64>,
}

/// What changed for a host that holds what it said it has [`Seen`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedUpdate {
    /// The list, when it changed.
    pub list: Option<ListUpdate>,
    /// Whether the list goes on below its last row, so that asking for more brings some.
    pub more: bool,
    /// The folder pane, when it changed.
    pub pane: Option<FolderPane>,
}

/// How a host comes by the list as it is now (`docs/list-feed.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListUpdate {
    /// The feed does not draw the list on screen: the host draws the mailbox-list snapshot.
    Elsewhere {
        /// Which state of the feed this is.
        revision: u64,
    },
    /// The whole list, in the place of whatever the host holds.
    Window(Window),
    /// What to do to the window the host holds.
    Changes(Changes),
}

/// The list and the pane as they are now, and the window the host was handed last.
#[derive(Debug, Default)]
pub(super) struct Out {
    /// The list's revision. It rises over every list of the app's life, so a revision never names
    /// two windows.
    revision: u64,
    asked: Option<Asked>,
    rows: Option<Vec<SnapshotRow>>,
    more: bool,
    /// How many rows were asked for.
    wanted: usize,
    handed: Option<Window>,
    pane: Option<FolderPane>,
}

impl Out {
    /// Makes `list` (the rows, whether more follow and how many were asked for, or `None` for a
    /// list that is not fed) and `pane` the current ones.
    ///
    /// Asking for more makes a new revision even when no row came of it: a host waits for an
    /// answer before it asks again.
    pub(super) fn publish(
        &mut self,
        asked: &Asked,
        list: Option<(Vec<SnapshotRow>, bool, usize)>,
        pane: FolderPane,
    ) {
        let (rows, more, wanted) = match list {
            Some((rows, more, wanted)) => (Some(rows), more, wanted),
            None => (None, false, 0),
        };
        let same_list = self.asked.as_ref() == Some(asked);
        let same_rows = match (&self.rows, &rows) {
            (Some(held), Some(rows)) => row_ops(held, rows).is_empty(),
            (None, None) => true,
            _ => false,
        };
        if !(same_list && same_rows && self.more == more && self.wanted == wanted) {
            self.revision += 1;
        }
        if !same_list {
            // Another list, even one with the same rows: it opens at its top.
            self.handed = None;
            self.asked = Some(asked.clone());
        }
        self.rows = rows;
        self.more = more;
        self.wanted = wanted;
        self.pane = Some(match self.pane.take() {
            Some(held) => held.followed_by(pane),
            None => pane,
        });
    }

    /// What a host that has `seen` lacks; `None` when it lacks nothing.
    pub(super) fn take(&mut self, seen: Seen) -> Option<FeedUpdate> {
        let list = (seen.list != Some(self.revision)).then(|| self.list_for(seen.list));
        let pane = self
            .pane
            .clone()
            .filter(|pane| seen.pane != Some(pane.revision));
        (list.is_some() || pane.is_some()).then_some(FeedUpdate {
            list,
            more: self.more,
            pane,
        })
    }

    fn list_for(&mut self, seen: Option<u64>) -> ListUpdate {
        let Some(rows) = &self.rows else {
            self.handed = None;
            return ListUpdate::Elsewhere {
                revision: self.revision,
            };
        };
        let window = Window {
            revision: self.revision,
            rows: rows.clone(),
        };
        // The changes are worked out from the window handed last. A host that holds another one,
        // because an update never reached it, gets everything.
        let update = match &self.handed {
            Some(handed) if seen == Some(handed.revision) => {
                ListUpdate::Changes(handed.changes_to(&window))
            }
            _ => ListUpdate::Window(window.clone()),
        };
        self.handed = Some(window);
        update
    }

    /// The rows as they are now, and whether more follow; `None` when the list is not fed.
    pub(super) fn current(&self) -> Option<(&[SnapshotRow], bool)> {
        self.rows.as_deref().map(|rows| (rows, self.more))
    }
}
