//! `From` conversions for the **mailbox list**: the snapshot a host renders, its flat and
//! threaded rows, and the accounts and folders of the pane beside them. Split out of `convert`
//! to keep each file under the 500-line limit; no FFI macros live here, so the generated
//! bindings are unaffected.

use mailcal_rules::{
    AccountFolderRow as AppAccountFolderRow, FlatRow as AppFlatRow,
    FolderDelete as AppFolderDelete, FolderRole as AppFolderRole, FolderRow as AppFolderRow,
    MoreOnServer as AppMoreOnServer, SnapshotRow as AppSnapshotRow,
    ThreadMessage as AppThreadMessage, ThreadRow as AppThreadRow,
};
use mailcal_viewmodel::{
    AccountRow as AppAccountRow, EmptyReason as AppEmptyReason, MailboxListSnapshot as AppSnapshot,
    SearchHorizon as AppSearchHorizon,
};

use crate::{
    AccountFolderRow, AccountRow, EmptyReason, FlatRow, FolderDelete, FolderRole, FolderRow,
    MailboxListSnapshot, MoreOnServer, SearchHorizon, SnapshotRow, ThreadMessage, ThreadRow,
    records_outbox::QueuedRow,
};

impl From<AppFolderRole> for FolderRole {
    fn from(role: AppFolderRole) -> Self {
        match role {
            AppFolderRole::Inbox => Self::Inbox,
            AppFolderRole::Drafts => Self::Drafts,
            AppFolderRole::Sent => Self::Sent,
            AppFolderRole::Archive => Self::Archive,
            AppFolderRole::Junk => Self::Junk,
            AppFolderRole::Trash => Self::Trash,
            AppFolderRole::Important => Self::Important,
            AppFolderRole::Other => Self::Other,
        }
    }
}

impl From<AppFolderDelete> for FolderDelete {
    fn from(delete: AppFolderDelete) -> Self {
        match delete {
            AppFolderDelete::Trash => Self::Trash,
            AppFolderDelete::Permanent => Self::Permanent,
            AppFolderDelete::Label => Self::Label,
        }
    }
}

impl From<AppFolderRow> for FolderRow {
    fn from(row: AppFolderRow) -> Self {
        Self {
            key: row.key,
            name: row.name,
            role: row.role.map(FolderRole::from),
            unread: row.unread,
            parent: row.parent,
            depth: row.depth,
            has_children: row.has_children,
            expanded: row.expanded,
            visible: row.visible,
            pending: row.pending,
            in_trash: row.in_trash,
            delete: row.delete.into(),
            editable: row.editable,
            accepts_folders: row.accepts_folders,
            accepts_messages: row.accepts_messages,
        }
    }
}

impl From<AppAccountRow> for AccountRow {
    fn from(row: AppAccountRow) -> Self {
        Self {
            id: row.id,
            email: row.email,
            name: row.name,
            expanded: row.expanded,
        }
    }
}

impl From<AppFlatRow> for FlatRow {
    fn from(row: AppFlatRow) -> Self {
        Self {
            account: row.account,
            key: row.key,
            subject: row.subject,
            from: row.from,
            avatar: row.avatar.into(),
            date: row.date,
            unread: row.unread,
            flagged: row.flagged,
            draft: row.kind == mailcal_rules::MessageKind::Draft,
            has_attachment: row.has_attachment,
            importance: row.importance.into(),
            preview: row.preview,
            labels: row.labels.shown.into_iter().map(Into::into).collect(),
            more_labels: row.labels.more,
        }
    }
}

impl From<AppThreadRow> for ThreadRow {
    fn from(row: AppThreadRow) -> Self {
        Self {
            account: row.account,
            thread_id: row.thread_id,
            latest_key: row.latest_key,
            subject: row.subject,
            latest_from: row.latest_from,
            avatar: row.avatar.into(),
            latest_date: row.latest_date,
            message_count: row.message_count,
            unread_count: row.unread_count,
            flagged: row.flagged,
            has_attachment: row.has_attachment,
            importance: row.importance.into(),
            preview: row.preview,
            labels: row.labels.shown.into_iter().map(Into::into).collect(),
            more_labels: row.labels.more,
            messages: row.messages.into_iter().map(ThreadMessage::from).collect(),
        }
    }
}

impl From<AppThreadMessage> for ThreadMessage {
    fn from(message: AppThreadMessage) -> Self {
        Self {
            account: message.account,
            key: message.key,
            from: message.from,
            avatar: message.avatar.into(),
            date: message.date,
            preview: message.preview,
            unread: message.unread,
            flagged: message.flagged,
            outgoing: message.kind == mailcal_rules::MessageKind::Sent,
            draft: message.kind == mailcal_rules::MessageKind::Draft,
            has_attachment: message.has_attachment,
            importance: message.importance.into(),
            labels: message.labels.shown.into_iter().map(Into::into).collect(),
            more_labels: message.labels.more,
        }
    }
}

impl From<AppSnapshotRow> for SnapshotRow {
    fn from(row: AppSnapshotRow) -> Self {
        match row {
            AppSnapshotRow::Flat(flat) => Self::Flat { row: flat.into() },
            AppSnapshotRow::Thread(thread) => Self::Thread { row: thread.into() },
        }
    }
}

impl From<AppAccountFolderRow> for AccountFolderRow {
    fn from(row: AppAccountFolderRow) -> Self {
        Self {
            account_id: row.account_id,
            folders: row.folders.into_iter().map(FolderRow::from).collect(),
            manages_folders: row.manages_folders,
        }
    }
}

impl From<AppSnapshot> for MailboxListSnapshot {
    fn from(snapshot: AppSnapshot) -> Self {
        Self {
            accounts: snapshot
                .accounts
                .into_iter()
                .map(AccountRow::from)
                .collect(),
            selected_account: snapshot.selected_account,
            folders: snapshot.folders.into_iter().map(FolderRow::from).collect(),
            account_folders: snapshot
                .account_folders
                .into_iter()
                .map(AccountFolderRow::from)
                .collect(),
            showing_outbox: snapshot.showing_outbox,
            showing_drafts: snapshot.showing_drafts,
            outbox: snapshot.outbox.into_iter().map(QueuedRow::from).collect(),
            unified_unread: snapshot.unified_unread,
            unified_expanded: snapshot.unified_expanded,
            selected: snapshot.selected,
            mode: snapshot.mode.into(),
            rows: snapshot.rows.into_iter().map(SnapshotRow::from).collect(),
            total: snapshot.total as u64,
            total_is_exact: snapshot.total_is_exact,
            search_horizon: snapshot.search_horizon.map(SearchHorizon::from),
            empty_reason: snapshot.empty_reason.map(EmptyReason::from),
            more_on_server: snapshot.more_on_server.map(MoreOnServer::from),
            list_view: snapshot.list_view.into(),
            search_scopes: snapshot.search_scopes.into(),
            list_menu: snapshot.list_menu.map(Into::into),
        }
    }
}

impl From<AppMoreOnServer> for MoreOnServer {
    fn from(more: AppMoreOnServer) -> Self {
        Self {
            account: more.account,
            folder: more.folder,
            months: u32::from(more.months),
            can_fetch_older: more.can_fetch_older,
            fetching: more.fetching,
        }
    }
}

impl From<AppEmptyReason> for EmptyReason {
    fn from(reason: AppEmptyReason) -> Self {
        match reason {
            AppEmptyReason::NoMail => Self::NoMail,
            AppEmptyReason::OutsideSyncDepth(months) => Self::OutsideSyncDepth {
                months: u32::from(months),
            },
            AppEmptyReason::Filtered(filter) => Self::Filtered {
                filter: filter.into(),
            },
        }
    }
}

impl From<AppSearchHorizon> for SearchHorizon {
    fn from(horizon: AppSearchHorizon) -> Self {
        match horizon {
            AppSearchHorizon::AllTime => Self::AllTime,
            AppSearchHorizon::Months(months) => Self::Months {
                months: u32::from(months),
            },
        }
    }
}
