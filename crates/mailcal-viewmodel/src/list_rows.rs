//! The rows of the mailbox list, and the list a row menu and the reading pane's next stop are
//! decided over (`docs/row-actions.md`, `docs/reading-actions.md`).
//!
//! Plain data over `engine-core` types, so a host without the engine facade (a browser) builds
//! the same rows and asks the same questions of them. Projecting them from the engine's
//! messages is `view`'s, behind the `engine` feature.

use engine_core::mail::Importance;

use crate::{
    avatar::Avatar,
    folders::AccountFolderRow,
    label_rows::RowLabels,
    row_reach::{AccountPlaces, MessageKind},
};

/// The list a row menu and the reading pane's next stop are decided over: its rows in the order
/// they are shown, and where each account's moves land.
#[derive(Debug, Clone, Copy)]
pub struct ListedRows<'s> {
    /// The rows, in the order the list shows them.
    pub rows: &'s [SnapshotRow],
    /// Where each account's moves land and which folders a conversation's move leaves alone
    /// ([`account_places`](crate::account_places)).
    pub places: &'s [AccountPlaces],
    /// Whether the list is of Drafts, where a conversation row opens the draft it summarises
    /// ([`conversation_opens`](crate::conversation_opens)).
    pub showing_drafts: bool,
    /// Every account's folders, in the pane's order: what the Move submenu lists.
    pub folders: &'s [AccountFolderRow],
    /// The account and folder the list is on, which the Move submenu leaves out; `None` for a
    /// list of more than one folder (the unified inbox, an account's all mail, a search).
    pub showing: Option<(&'s str, &'s str)>,
}

/// One mailbox-list row: a single message (flat) or a conversation (threaded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotRow {
    /// A single message.
    Flat(FlatRow),
    /// A conversation summary.
    Thread(ThreadRow),
}

/// A single message row (flat mode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatRow {
    /// The id of the account this message belongs to.
    pub account: String,
    /// The message's provider key (stable identity).
    pub key: String,
    /// The subject (empty if none).
    pub subject: String,
    /// The sender's display name, falling back to their email address when the header carried
    /// no name (empty if there's no sender at all). The reading view carries the full
    /// `Name <email>`; a list row shows just the friendlier name.
    pub from: String,
    /// The sender's bare email address (empty if there's no sender).
    ///
    /// Not for display; [`from`](Self::from) is what a row shows. This is the identity the
    /// avatar is *of*, kept so the app layer can resolve a photo for it without re-deriving
    /// which sender a row names. It is deliberately **not** carried across the FFI: no client
    /// draws it, and a field nobody reads is a field that drifts.
    pub from_address: String,
    /// The sender's monogram, colour and photo.
    pub avatar: Avatar,
    /// The received date, formatted (empty if unknown).
    pub date: String,
    /// Whether the message is unread.
    pub unread: bool,
    /// Whether the message is flagged (`$flagged`).
    pub flagged: bool,
    /// Whether the provider says the message has a non-inline attachment.
    pub has_attachment: bool,
    /// The importance its sender stated (`docs/importance.md`). A row draws a glyph for high and
    /// for low, and none for normal.
    pub importance: Importance,
    /// A short body-preview snippet for a two-line list row (empty if the provider didn't supply
    /// one; Microsoft 365 and JMAP populate it; IMAP does not yet).
    pub preview: String,
    /// What the message is to its account; [`ThreadMessage::kind`].
    pub kind: MessageKind,
    /// The keys of the folders it is filed in; [`ThreadMessage::folders`].
    pub folders: Vec<String>,
    /// The labels it carries (`docs/labels.md`): empty until the app fills them from the
    /// account's list.
    pub labels: RowLabels,
}

/// A conversation row (threaded mode): a thread and its summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadRow {
    /// The id of the account this conversation belongs to.
    pub account: String,
    /// The thread's id (stable identity for expansion/actions).
    pub thread_id: String,
    /// The thread's representative message; its latest **in-scope** message (the newest one that
    /// touches the viewed folder). A folder lists and orders a thread by this, and it's what a
    /// host opens from the row; the owner's own Sent replies filed elsewhere ride in
    /// [`Self::messages`] for reference but don't become the thread's face in the folder.
    pub latest_key: String,
    /// The representative (latest in-scope) message's subject (empty if none).
    pub subject: String,
    /// The representative (latest in-scope) message's sender: its display name, falling back to
    /// the email address when the header carried no name (empty if none).
    pub latest_from: String,
    /// The latest message's sender address (empty if there is none); see
    /// [`FlatRow::from_address`].
    pub latest_from_address: String,
    /// The latest sender's monogram, colour and photo.
    pub avatar: Avatar,
    /// The representative (latest in-scope) message's date, formatted (empty if unknown).
    pub latest_date: String,
    /// How many messages the thread holds.
    pub message_count: u32,
    /// How many of the messages it received are unread. The owner's own messages are not
    /// counted: marking the conversation read does not reach them (`docs/row-actions.md`).
    pub unread_count: u32,
    /// Whether any message in the conversation is flagged, which is when its row menu offers
    /// to clear the flag (`docs/row-actions.md`).
    pub flagged: bool,
    /// Whether any message in the conversation has a non-inline attachment.
    pub has_attachment: bool,
    /// The conversation's importance: high when any of its messages is, low only when every one
    /// is, else normal (`docs/importance.md`).
    pub importance: Importance,
    /// The labels any of its messages carries, once each, in the account's order
    /// (`docs/labels.md`).
    pub labels: RowLabels,
    /// A short preview snippet of the representative message's body (empty if none), for a
    /// two-line list row.
    pub preview: String,
    /// Every message on the thread, **newest first**: the whole conversation (received and
    /// the owner's own Sent replies alike), so a host can expand the row into a stacked
    /// reading view and open any message. Note the first entry is the newest message *overall*,
    /// which may be an out-of-folder Sent reply: not necessarily [`Self::latest_key`] (the
    /// latest **in-scope** message the summary reflects).
    pub messages: Vec<ThreadMessage>,
}

/// One message within an expanded conversation. A [`ThreadRow`] carries the full, ordered set
/// so a host renders the whole thread; including the account owner's own Sent replies filed
/// in another folder, and can open any message for reading by its `key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadMessage {
    /// The id of the account this message belongs to.
    pub account: String,
    /// The message's provider key (stable identity; what a host opens for reading).
    pub key: String,
    /// The sender's display name, falling back to the email address when the header carried no
    /// name (empty if none).
    pub from: String,
    /// The sender's bare email address (empty if none); see [`FlatRow::from_address`].
    pub from_address: String,
    /// The sender's monogram, colour and photo.
    pub avatar: Avatar,
    /// The message's date, formatted (empty if unknown).
    pub date: String,
    /// A short preview snippet for the collapsed card (empty if none).
    pub preview: String,
    /// Whether the message is unread.
    pub unread: bool,
    /// Whether the message is flagged (`$flagged`).
    pub flagged: bool,
    /// What the message is to its account: received, sent by the owner, or a draft. Drives
    /// the "Sent" and "Draft" badges and what the row menu offers (`docs/row-actions.md`).
    pub kind: MessageKind,
    /// Whether the message has a non-inline attachment.
    pub has_attachment: bool,
    /// The importance its sender stated; [`FlatRow::importance`].
    pub importance: Importance,
    /// The keys of the folders the message is filed in, for the row menu's question of what a
    /// move would take. Not carried across the FFI, for [`FlatRow::from_address`]'s reason.
    pub folders: Vec<String>,
    /// The labels the message carries; [`FlatRow::labels`].
    pub labels: RowLabels,
}
