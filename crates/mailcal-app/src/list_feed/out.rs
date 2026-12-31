//! What a host is handed: a window first, then the changes to it.

use mailcal_rules::SnapshotRow;
use mailcal_viewmodel::{Changes, EmptyReason, ViewMode, Window, row_ops};

use super::pane::FolderPane;
use crate::{Scope, snapshot::Asked};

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
    /// The list all of this but the pane is about.
    pub name: ListName,
    /// Whether the list goes on below its last row, so that asking for more brings some.
    pub more: bool,
    /// Why the list has no rows, as the snapshot says it. `None` while it has some, while its
    /// folder was not looked at yet, and for a list that is drawn elsewhere.
    pub empty_reason: Option<EmptyReason>,
    /// The folder pane, when it changed.
    pub pane: Option<FolderPane>,
}

/// Which list an update is about, in the words of the snapshot's fields of the same names.
///
/// The same folder opened again has the same name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListName {
    /// The account in view, `None` in the unified inbox and in the Outbox.
    pub selected_account: Option<String>,
    /// The key of the folder in view, `None` for a whole account and wherever no account is.
    pub selected: Option<String>,
    /// Whether it is the Outbox.
    pub showing_outbox: bool,
    /// How its rows are grouped.
    pub mode: ViewMode,
}

impl ListName {
    fn of(asked: &Asked) -> Self {
        Self {
            selected_account: asked.scope.account().map(|id| id.as_str().to_owned()),
            selected: asked.scope.folder().map(str::to_owned),
            showing_outbox: asked.scope == Scope::Outbox,
            mode: asked.mode,
        }
    }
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
    /// `None` for a list that is not fed.
    fed: Option<Fed>,
    handed: Option<Window>,
    pane: Option<FolderPane>,
}

/// A list that is fed, as it is now.
#[derive(Debug)]
pub(super) struct Fed {
    pub(super) rows: Vec<SnapshotRow>,
    pub(super) more: bool,
    /// How many rows were asked for.
    pub(super) wanted: usize,
    pub(super) empty_reason: Option<EmptyReason>,
}

impl Fed {
    /// Whether a host that has this one lacks nothing of `next`.
    fn says(&self, next: &Self) -> bool {
        (self.more, self.wanted, &self.empty_reason) == (next.more, next.wanted, &next.empty_reason)
            && row_ops(&self.rows, &next.rows).is_empty()
    }
}

impl Out {
    /// Makes `fed` the list as it is now, `None` for one that is not fed.
    ///
    /// Asking for more makes a new revision even when no row came of it: a host waits for an
    /// answer before it asks again.
    pub(super) fn publish(&mut self, asked: &Asked, fed: Option<Fed>) {
        let same_list = self.asked.as_ref() == Some(asked);
        let same = match (&self.fed, &fed) {
            (Some(held), Some(fed)) => held.says(fed),
            (None, None) => true,
            _ => false,
        };
        if !(same_list && same) {
            self.revision += 1;
        }
        if !same_list {
            // Another list, even one with the same rows: it opens at its top.
            self.handed = None;
            self.asked = Some(asked.clone());
        }
        self.fed = fed;
    }

    /// Makes `pane` the current one.
    pub(super) fn publish_pane(&mut self, pane: FolderPane) {
        self.pane = Some(match self.pane.take() {
            Some(held) => held.followed_by(pane),
            None => pane,
        });
    }

    /// What a host that has `seen` lacks; `None` when it lacks nothing, and until a list was read.
    pub(super) fn take(&mut self, seen: Seen) -> Option<FeedUpdate> {
        let name = ListName::of(self.asked.as_ref()?);
        let list = (seen.list != Some(self.revision)).then(|| self.list_for(seen.list));
        let pane = self
            .pane
            .clone()
            .filter(|pane| seen.pane != Some(pane.revision));
        (list.is_some() || pane.is_some()).then_some(FeedUpdate {
            list,
            name,
            more: self.fed.as_ref().is_some_and(|fed| fed.more),
            empty_reason: self.fed.as_ref().and_then(|fed| fed.empty_reason),
            pane,
        })
    }

    fn list_for(&mut self, seen: Option<u64>) -> ListUpdate {
        let Some(Fed { rows, .. }) = &self.fed else {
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
        self.fed.as_ref().map(|fed| (&fed.rows[..], fed.more))
    }
}
