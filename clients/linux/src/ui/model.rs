//! Pure Linux-client state projections shared by the GTK widgets.

use std::collections::HashSet;

use mailcal_bindings::{
    Avatar, MailboxListSnapshot, ReadingSnapshot, SelectedRow, SnapshotRow, Swatch, ThreadMessage,
    ThreadRow, ViewMode,
};

use super::{avatar::AvatarData, mailbox::ThreadKey};
use crate::l10n;

/// How many messages or conversations the list holds, for its header, or nothing where nobody has
/// counted them (`docs/folder-pane.md`, rule 39).
pub(super) fn list_count(snapshot: &MailboxListSnapshot) -> String {
    // The Outbox builds no mail list, so `total` is 0 there: counting conversations would
    // say "0 conversations" over a list of messages the user can see. The same sentence the
    // pane badge speaks, so the two agree (`docs/folder-pane.md`, rule 13).
    if snapshot.showing_outbox {
        let waiting = i64::try_from(snapshot.outbox.len()).unwrap_or(i64::MAX);
        return l10n::a11y_outbox_count(waiting);
    }
    if !snapshot.total_is_exact {
        return String::new();
    }
    let total = i64::try_from(snapshot.total).unwrap_or(i64::MAX);
    match snapshot.mode {
        ViewMode::Flat => l10n::mailbox_count_messages(total),
        ViewMode::Threaded => l10n::mailbox_count_conversations(total),
    }
}

#[cfg(test)]
pub(super) fn empty_mailbox() -> MailboxListSnapshot {
    use mailcal_bindings::{ListSort, ListSortDirection, ListSortKey, ListView};

    MailboxListSnapshot {
        accounts: Vec::new(),
        selected_account: None,
        folders: Vec::new(),
        account_folders: Vec::new(),
        unified_unread: 0,
        unified_expanded: true,
        selected: None,
        mode: ViewMode::Threaded,
        rows: Vec::new(),
        total: 0,
        total_is_exact: false,
        // No search has run, so there is no depth to state.
        search_horizon: None,
        // Nor is there a folder on screen to explain the emptiness of.
        empty_reason: None,
        more_on_server: None,
        // Newest on top and unfiltered, with no menu until the core says what the list offers.
        list_view: ListView {
            filter: None,
            sort: ListSort {
                key: ListSortKey::Date,
                direction: ListSortDirection::Descending,
            },
        },
        list_menu: None,
        // No scopes until the core offers them.
        search_scopes: mailcal_bindings::SearchScopeMenu::default(),
        // No Outbox: this client draws none yet (`docs/sending.md`, "Known gaps"), and an
        // empty one would take the row off screen in any case (`docs/folder-pane.md`,
        // rule 18).
        showing_outbox: false,
        showing_drafts: false,
        outbox: Vec::new(),
    }
}

/// An avatar with no letters, for a row this client builds by hand.
///
/// Deliberately not a `Default` on the FFI record: a blank avatar has to be something a caller
/// chose, never something it got by forgetting a field.
pub(super) fn blank_avatar() -> Avatar {
    Avatar {
        initials: String::new(),
        light: Swatch {
            background: String::new(),
            text: String::new(),
            border: String::new(),
        },
        dark: Swatch {
            background: String::new(),
            text: String::new(),
            border: String::new(),
        },
        image_path: None,
    }
}

pub(super) fn empty_reading() -> ReadingSnapshot {
    ReadingSnapshot {
        importance_banner: None,
        key: String::new(),
        subject: String::new(),
        from: String::new(),
        avatar: blank_avatar(),
        to: String::new(),
        cc: String::new(),
        bcc: String::new(),
        html: None,
        plain: None,
        has_remote_images: false,
        load_error: false,
        attachments: Vec::new(),
        invitation: None,
        pending: false,
        labels: Vec::new(),
        from_name: String::new(),
        from_address: String::new(),
        sent_by_name: String::new(),
        sent_by_address: String::new(),
        to_people: Vec::new(),
        cc_people: Vec::new(),
        bcc_people: Vec::new(),
        default_reply_all: false,
        from_file: false,
        date: String::new(),
    }
}

/// The representative message selected from a flat or threaded mailbox row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenedMessage {
    pub(crate) account: String,
    pub(crate) key: String,
    pub(crate) subject: String,
    pub(crate) from: String,
    pub(crate) date: String,
    pub(crate) avatar: AvatarData,
}

impl OpenedMessage {
    pub(crate) fn from_row(row: &SnapshotRow) -> Self {
        match row {
            SnapshotRow::Flat { row } => Self {
                account: row.account.clone(),
                key: row.key.clone(),
                subject: row.subject.clone(),
                from: row.from.clone(),
                date: row.date.clone(),
                avatar: AvatarData::from(&row.avatar),
            },
            SnapshotRow::Thread { row } => Self::from_thread(row),
        }
    }

    /// The message the conversation row summarises: its latest **in-scope** message.
    pub(crate) fn from_thread(row: &ThreadRow) -> Self {
        Self {
            account: row.account.clone(),
            key: row.latest_key.clone(),
            subject: row.subject.clone(),
            from: row.latest_from.clone(),
            date: row.latest_date.clone(),
            avatar: AvatarData::from(&row.avatar),
        }
    }

    /// One message of `thread`, under the conversation's subject, as its sub-row shows it: a
    /// message on a thread carries no subject of its own.
    pub(crate) fn from_member(thread: &ThreadRow, message: &ThreadMessage) -> Self {
        Self {
            account: message.account.clone(),
            key: message.key.clone(),
            subject: thread.subject.clone(),
            from: message.from.clone(),
            date: message.date.clone(),
            avatar: AvatarData::from(&message.avatar),
        }
    }
}

/// The message selecting a conversation opens, and whether it is a draft: its newest, whatever
/// its kind, a Sent reply filed elsewhere or a draft included (`docs/row-actions.md`, rules 2 and
/// 8). In Drafts it is the newest draft, the one the row summarises (`docs/drafts.md`).
pub(crate) fn representative(row: &ThreadRow, showing_drafts: bool) -> (OpenedMessage, bool) {
    let message = if showing_drafts {
        row.messages
            .iter()
            .find(|message| message.key == row.latest_key)
    } else {
        row.messages.first()
    };
    match message.or(row.messages.first()) {
        Some(message) => (OpenedMessage::from_member(row, message), message.draft),
        None => (OpenedMessage::from_thread(row), showing_drafts),
    }
}

/// The conversations still expanded once `selected` is the selection, out of `expanded`
/// (`docs/row-actions.md`, rule 8).
///
/// One row picked keeps open only the conversation it is, so leaving a conversation folds it
/// away, even one opened by its chevron. Several rows picked, or none, change nothing: adding a
/// conversation to a set expands nothing, and a selection emptied by an archive is not the user
/// leaving anything.
pub(crate) fn kept_expanded(
    expanded: &HashSet<ThreadKey>,
    selected: &[SelectedRow],
) -> HashSet<ThreadKey> {
    match selected {
        [SelectedRow::Thread { account, thread_id }] => {
            let holding = ThreadKey::new(account, thread_id);
            expanded
                .iter()
                .filter(|thread| **thread == holding)
                .cloned()
                .collect()
        }
        [SelectedRow::Message { .. }] => HashSet::new(),
        _ => expanded.clone(),
    }
}

/// Per-message reading state owned by the Linux host.
pub(crate) struct ReadingState {
    pub(crate) opened: Option<OpenedMessage>,
    pub(crate) snapshot: ReadingSnapshot,
    pub(crate) load_remote_images: bool,
}

impl ReadingState {
    pub(crate) fn new(snapshot: ReadingSnapshot) -> Self {
        Self {
            opened: None,
            snapshot,
            load_remote_images: false,
        }
    }

    pub(crate) fn open(&mut self, message: OpenedMessage) {
        self.opened = Some(message);
        self.load_remote_images = false;
    }

    pub(crate) fn close(&mut self) {
        self.opened = None;
        self.load_remote_images = false;
    }

    pub(crate) fn matches_opened(&self) -> bool {
        self.opened
            .as_ref()
            .is_some_and(|message| message.key == self.snapshot.key)
    }

    /// Whether the opened message's *body* has arrived, not merely its key. The core publishes a
    /// reading surface as soon as the selection changes, so a snapshot can carry the right key with
    /// neither body part filled in, and a reply raised then sends the core to the server for the
    /// message it quotes.
    ///
    /// Only showcase mode waits on this, so it is compiled out of a release build with the rest of
    /// that path.
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    pub(crate) fn body_arrived(&self) -> bool {
        self.matches_opened()
            && (self.snapshot.html.as_deref().is_some_and(|b| !b.is_empty())
                || self
                    .snapshot
                    .plain
                    .as_deref()
                    .is_some_and(|b| !b.is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use mailcal_bindings::{FlatRow, ReadingSnapshot, SnapshotRow, ThreadRow};

    use super::{AvatarData, OpenedMessage, ReadingState, blank_avatar};

    fn empty_reading(key: &str) -> ReadingSnapshot {
        ReadingSnapshot {
            labels: Vec::new(),
            importance_banner: None,
            avatar: crate::ui::model::blank_avatar(),
            key: key.to_owned(),
            subject: String::new(),
            from: String::new(),
            to: String::new(),
            cc: String::new(),
            bcc: String::new(),
            html: None,
            plain: None,
            has_remote_images: false,
            load_error: false,
            attachments: Vec::new(),
            invitation: None,
            pending: false,
            from_name: String::new(),
            from_address: String::new(),
            sent_by_name: String::new(),
            sent_by_address: String::new(),
            to_people: Vec::new(),
            cc_people: Vec::new(),
            bcc_people: Vec::new(),
            default_reply_all: false,
            from_file: false,
            date: String::new(),
        }
    }

    #[test]
    fn flat_and_thread_rows_open_their_representative_message() {
        let flat = SnapshotRow::Flat {
            row: FlatRow {
                labels: Vec::new(),
                more_labels: 0,
                importance: mailcal_bindings::MessageImportance::Normal,
                avatar: crate::ui::model::blank_avatar(),
                account: "account-a".to_owned(),
                key: "message-a".to_owned(),
                subject: "Flat subject".to_owned(),
                from: "flat@example.test".to_owned(),
                date: "2026-07-20".to_owned(),
                unread: true,
                flagged: false,
                draft: false,
                has_attachment: false,
                preview: String::new(),
            },
        };
        let thread = SnapshotRow::Thread {
            row: ThreadRow {
                labels: Vec::new(),
                more_labels: 0,
                importance: mailcal_bindings::MessageImportance::Normal,
                avatar: crate::ui::model::blank_avatar(),
                account: "account-b".to_owned(),
                thread_id: "thread-b".to_owned(),
                latest_key: "message-b".to_owned(),
                subject: "Thread subject".to_owned(),
                latest_from: "thread@example.test".to_owned(),
                latest_date: "2026-07-19".to_owned(),
                message_count: 2,
                unread_count: 0,
                flagged: false,
                has_attachment: true,
                preview: String::new(),
                messages: Vec::new(),
            },
        };

        assert_eq!(OpenedMessage::from_row(&flat).key, "message-a");
        assert_eq!(OpenedMessage::from_row(&thread).key, "message-b");
        assert_eq!(OpenedMessage::from_row(&thread).from, "thread@example.test");
    }

    #[test]
    fn opening_a_new_message_resets_remote_content_and_rejects_stale_bodies() {
        let mut state = ReadingState::new(empty_reading("old"));
        state.load_remote_images = true;

        state.open(OpenedMessage {
            account: "account".to_owned(),
            key: "new".to_owned(),
            subject: "Subject".to_owned(),
            from: "sender@example.test".to_owned(),
            date: "2026-07-20".to_owned(),
            avatar: AvatarData::from(&blank_avatar()),
        });

        assert!(!state.load_remote_images);
        assert!(!state.matches_opened());
        state.snapshot = empty_reading("new");
        assert!(state.matches_opened());
    }

    #[test]
    fn a_matching_key_is_not_yet_an_arrived_body() {
        let mut state = ReadingState::new(empty_reading("new"));
        state.open(OpenedMessage {
            account: "account".to_owned(),
            key: "new".to_owned(),
            subject: "Subject".to_owned(),
            from: "sender@example.test".to_owned(),
            date: "2026-07-20".to_owned(),
            avatar: AvatarData::from(&blank_avatar()),
        });

        // The core publishes the reading surface on selection, before either body part is filled
        // in. Anything that seeds a composer from the body must wait for this, not for the key.
        assert!(state.matches_opened());
        assert!(!state.body_arrived());

        state.snapshot.html = Some(String::new());
        assert!(!state.body_arrived(), "an empty body has not arrived");

        state.snapshot.plain = Some("Body".to_owned());
        assert!(state.body_arrived());
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod conversation_tests;
