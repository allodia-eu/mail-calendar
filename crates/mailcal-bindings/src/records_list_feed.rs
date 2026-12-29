//! The FFI records of the list feed: a mail list as a window of rows and then the changes to it,
//! and the folder pane beside it (`docs/list-feed.md`).

use mailcal_app::{
    FeedUpdate as AppFeedUpdate, FolderPane as AppFolderPane, ListName as AppListName,
    ListUpdate as AppListUpdate, Seen as AppSeen,
};
use mailcal_viewmodel::RowOp as AppRowOp;

use crate::{AccountFolderRow, AccountRow, EmptyReason, SnapshotRow, ViewMode};

/// The revisions a client holds, `None` for what it holds nothing of. The first call passes `None`
/// for both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct ListFeedSeen {
    /// The revision of the last [`ListUpdate`] taken in, whichever kind it was.
    pub list: Option<u64>,
    /// The revision of the [`ListFeedPane`] held.
    pub pane: Option<u64>,
}

/// What a client that holds what it said it has [`ListFeedSeen`] lacks.
#[derive(uniffi::Record)]
pub struct ListFeedUpdate {
    /// The list, or `None` when the rows held are still right.
    pub list: Option<ListUpdate>,
    /// The list that `list`, `more` and `empty_reason` are about. Always set, also when `list` is
    /// `None`.
    pub name: ListName,
    /// Whether rows follow the last one: ask for them with `Intent::ShowMore`. Always set, also
    /// when `list` is `None`.
    pub more: bool,
    /// Why the list has no rows, as `MailboxListSnapshot::empty_reason` says it. `None` while it
    /// has some, while its folder was not looked at yet, and for a list that is `Elsewhere`.
    /// Always the present answer, also when `list` is `None`.
    pub empty_reason: Option<EmptyReason>,
    /// The folder pane, or `None` when the one held is still right.
    pub pane: Option<ListFeedPane>,
}

/// Which list an update is about: the fields of the same names in `MailboxListSnapshot`.
///
/// A client shows an update only while this is the list on its screen (`docs/list-feed.md`). The
/// same folder opened again has the same name.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ListName {
    /// The account in view, or `None` in the unified inbox and in the Outbox.
    pub selected_account: Option<String>,
    /// The key of the folder in view, or `None` where no folder is.
    pub selected: Option<String>,
    /// Whether it is the Outbox.
    pub showing_outbox: bool,
    /// How its rows are grouped.
    pub mode: ViewMode,
}

/// How a client comes by the list as it is now.
#[derive(Clone, uniffi::Enum)]
pub enum ListUpdate {
    /// The list on screen is not fed: draw `MailcalApp::mailbox_list` until a `Window` comes.
    Elsewhere {
        /// Goes into [`ListFeedSeen::list`], as a window's does.
        revision: u64,
    },
    /// The whole list, in the place of whatever is held.
    Window {
        /// Which state of the list these are the rows of.
        revision: u64,
        /// The rows, in the order the list shows them: those of `MailboxListSnapshot::rows`.
        rows: Vec<SnapshotRow>,
    },
    /// What turns the rows held into the list as it is now.
    Changes {
        /// The revision these apply to, and to no other. A client that holds another one passes
        /// `None` for the list in its next call and gets a `Window`.
        base: u64,
        /// The revision they make.
        revision: u64,
        /// The changes, applied one after another. Empty when asking for more brought no row.
        ops: Vec<ListOp>,
    },
}

/// One change to the rows held. Its position counts in the list as the ops before it left it.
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

/// What the folder pane draws of the accounts: the fields of the same names in
/// `MailboxListSnapshot`.
#[derive(uniffi::Record)]
pub struct ListFeedPane {
    /// Which state of the pane this is.
    pub revision: u64,
    /// The accounts, in order, with the state of each tree.
    pub accounts: Vec<AccountRow>,
    /// Each account's folders, with their unread counts.
    pub account_folders: Vec<AccountFolderRow>,
    /// Whether the All Accounts group is open.
    pub unified_expanded: bool,
    /// The unread messages of every Inbox together.
    pub unified_unread: u32,
}

impl From<ListFeedSeen> for AppSeen {
    fn from(seen: ListFeedSeen) -> Self {
        Self {
            list: seen.list,
            pane: seen.pane,
        }
    }
}

impl From<AppFeedUpdate> for ListFeedUpdate {
    fn from(update: AppFeedUpdate) -> Self {
        Self {
            list: update.list.map(Into::into),
            name: update.name.into(),
            more: update.more,
            empty_reason: update.empty_reason.map(Into::into),
            pane: update.pane.map(Into::into),
        }
    }
}

impl From<AppListName> for ListName {
    fn from(name: AppListName) -> Self {
        Self {
            selected_account: name.selected_account,
            selected: name.selected,
            showing_outbox: name.showing_outbox,
            mode: name.mode.into(),
        }
    }
}

impl From<AppListUpdate> for ListUpdate {
    fn from(update: AppListUpdate) -> Self {
        match update {
            AppListUpdate::Elsewhere { revision } => Self::Elsewhere { revision },
            AppListUpdate::Window(window) => Self::Window {
                revision: window.revision,
                rows: window.rows.into_iter().map(Into::into).collect(),
            },
            AppListUpdate::Changes(changes) => Self::Changes {
                base: changes.base,
                revision: changes.revision,
                ops: changes.ops.into_iter().map(Into::into).collect(),
            },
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

impl From<AppFolderPane> for ListFeedPane {
    fn from(pane: AppFolderPane) -> Self {
        Self {
            revision: pane.revision,
            accounts: pane.accounts.into_iter().map(Into::into).collect(),
            account_folders: pane.account_folders,
            unified_expanded: pane.unified_expanded,
            unified_unread: pane.unified_unread,
        }
    }
}
