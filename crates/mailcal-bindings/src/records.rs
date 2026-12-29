//! The FFI record/enum mirror types: the immutable snapshots and rows a host renders.
//!
//! Split out of `lib.rs` to keep it under the 500-line limit. These derive the UniFFI
//! scaffolding (so the generated Swift/Kotlin see them), and `convert.rs` maps them from
//! the pure `mailcal-rules` and `mailcal-viewmodel` types. `lib.rs` re-exports them so the FFI
//! object and the conversions reference them at the crate root.
//!
//! The Settings-surface records live in the `settings` submodule, to keep this file under the
//! 500-line limit; `lib.rs` re-exports both halves, so the split is invisible to a host. The
//! folder-pane types are `mailcal-rules`' own, exported as they are declared there.

pub(crate) mod labels;
pub(crate) mod list_view;
pub(crate) mod search;
pub(crate) mod settings;

use mailcal_rules::{AccountFolderRow, FolderRow};

use crate::{
    composer_importance::MessageImportance,
    records::{
        labels::LabelLook,
        list_view::{ListFilter, ListView, ListViewMenu},
        search::SearchScopeMenu,
    },
    records_avatar::Avatar,
    records_outbox::QueuedRow,
};

/// An immutable snapshot of the display-timezone setting for a host to render.
#[derive(uniffi::Record)]
pub struct TimeZoneSnapshot {
    /// The active display zone's IANA id (what the agenda is shown in).
    pub active: String,
}

/// An immutable reading-view snapshot for a host to render: the open message's body.
#[derive(uniffi::Record)]
pub struct ReadingSnapshot {
    /// The provider key of the message this body is for, so a host can match it to the
    /// row it opened and ignore a stale snapshot (empty before any message is opened).
    pub key: String,
    /// The subject, empty when the message has none: the header's title for a message opened
    /// without a list row behind it, such as a notification tap the list does not hold yet.
    #[uniffi(default = "")]
    pub subject: String,
    /// The sender as `Name <email>` (bare `email` if unnamed, empty if none) for the header.
    pub from: String,
    /// The sender's monogram, colour and photo. Decoration; hide it from assistive
    /// technology; the row already announces the sender.
    pub avatar: Avatar,
    /// The `To` recipients, formatted for display and comma-joined; empty when none.
    pub to: String,
    /// The `Cc` recipients, formatted and comma-joined; empty when none.
    pub cc: String,
    /// The `Bcc` recipients, formatted and comma-joined; empty when none. Present only on the
    /// sender's own Sent/Drafts copy, so the sender can see whom they Bcc'd.
    pub bcc: String,
    /// The **sanitised** HTML body, when the message has an HTML part (presentational CSS
    /// preserved; scripts/handlers/frames stripped). A host wraps it with
    /// `render_message_html` and renders it in a WebView with scripting off and navigation
    /// blocked.
    pub html: Option<String>,
    /// The plain-text body, when the message has one: the fallback when `html` is
    /// `None`.
    pub plain: Option<String>,
    /// Whether the HTML references a remote resource blocked by default: the signal to
    /// offer a "load remote images" confirmation, then re-render with
    /// `render_message_html(.., load_remote_images = true)`.
    pub has_remote_images: bool,
    /// Whether the body could not be fetched (a provider/network error), as distinct from a
    /// message that has no body. A host shows a "couldn't load; retry" affordance for this.
    pub load_error: bool,
    /// Downloadable attachments decoded from the message source.
    ///
    /// A meeting invitation's `text/calendar` payload is **not** here; it is an alternative
    /// body part, consumed into [`Self::invitation`]. A calendar file the sender explicitly
    /// attached (Gmail's duplicate `invite.ics`, a published `.ics`) still appears.
    pub attachments: Vec<AttachmentRow>,
    /// The meeting-invitation card, when this message carries an iTIP object warranting one;
    /// `None` for ordinary mail. Draw it **above** the body.
    pub invitation: Option<crate::records_invitation::InvitationCard>,
    /// The importance banner above the body, when the sender stated one other than normal:
    /// "sent with high importance" or "with low importance". `None` draws none.
    #[uniffi(default = None)]
    pub importance_banner: Option<MessageImportance>,
    /// The open for `key` is still running and has been long enough to be worth saying so:
    /// show the loading indicator, and **only** then.
    ///
    /// Never show one merely because no snapshot has arrived for the message being opened. A
    /// stored body comes back in milliseconds, so a spinner on every open appears and vanishes
    /// within an eyeblink and reads as flicker; until this is set, draw the body area empty and
    /// let the header the list row already gave you carry the pane. The core times the wait, so
    /// every platform draws the same conclusion.
    pub pending: bool,
    /// The labels the message carries, all of them, for the header (`docs/labels.md`). A press
    /// searches the label's `id` within the message's account (`MessageLabelsIntent::Search`).
    #[uniffi(default = [])]
    pub labels: Vec<LabelLook>,
    /// The sender's display name, trimmed; empty when the header carried none, and the header
    /// then names the sender by [`Self::from_address`]. `from` is the two joined.
    #[uniffi(default = "")]
    pub from_name: String,
    /// The sender's address; empty when there's no sender.
    #[uniffi(default = "")]
    pub from_address: String,
    /// The display name of who sent the message when its `Sender` is not its `From`; empty when
    /// there is no such person or the header carried no name.
    #[uniffi(default = "")]
    pub sent_by_name: String,
    /// The address of who sent the message when its `Sender` is not its `From`; empty when there
    /// is no such person. The header then reads "sent by on behalf of from".
    #[uniffi(default = "")]
    pub sent_by_address: String,
    /// The people of `to`, in the header's order, name and address apart, for a header that
    /// shows them by name and keeps the addresses for its details. No client splits `to`.
    #[uniffi(default = [])]
    pub to_people: Vec<MailPerson>,
    /// The people of `cc`, as [`Self::to_people`].
    #[uniffi(default = [])]
    pub cc_people: Vec<MailPerson>,
    /// The people of `bcc`, as [`Self::to_people`].
    #[uniffi(default = [])]
    pub bcc_people: Vec<MailPerson>,
    /// Whether a phone's reply button answers everyone (`docs/reading-actions.md`): true when
    /// reply-all would reach someone a plain reply does not. False until the body has arrived.
    #[uniffi(default = false)]
    pub default_reply_all: bool,
    /// Whether the message is a file opened from outside the app, such as a saved `.eml`, rather
    /// than a message in a mailbox. It decides what the reading view offers
    /// (`docs/reading-actions.md`): a message from a file offers Print and its attachments, and
    /// nothing that replies, moves, marks or files, since no account is behind it.
    #[uniffi(default = false)]
    pub from_file: bool,
    /// The message's date in the form a list row carries it, for a reader with no row behind
    /// it: set for a message from a file, empty for a mailbox message, whose header takes its
    /// row's date.
    #[uniffi(default = "")]
    pub date: String,
}

/// A person an open message names, with the name and the address apart.
#[derive(uniffi::Record)]
pub struct MailPerson {
    /// The display name, trimmed; empty when the header carried none, and a client then names
    /// the person by `address`.
    pub name: String,
    /// The address.
    pub address: String,
}

/// One downloadable attachment in the reading view.
#[derive(uniffi::Record)]
pub struct AttachmentRow {
    /// Message-scoped attachment id; pass it back to save this part.
    pub id: u32,
    /// Suggested display/download file name.
    pub file_name: String,
    /// Media type, e.g. `application/pdf`.
    pub media_type: String,
    /// Decoded byte length.
    pub size: u64,
    /// Whether opening it shows it as a message in a reading window of its own
    /// ([`crate::MailcalApp::open_message_attachment`]) rather than handing it to the system.
    #[uniffi(default = false)]
    pub opens_as_message: bool,
}

/// How the mailbox list is grouped.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ViewMode {
    /// A flat list of messages, newest first.
    Flat,
    /// Conversations grouped by thread, newest activity first.
    Threaded,
}

/// The state of the most recent calendar write (create/edit/delete) pulled after a
/// `Surface::CalendarStatus` signal. A host shows a small in-calendar spinner while `Saving`
/// and, briefly, the terminal state.
///
/// A failure is one of two sentences: `NotSaved` (nothing changed on the server) and
/// `Unconfirmed` (the change may have landed, and the next sync settles which).
///
/// `Copy` and the value derives are for Linux, as on [`ResponseStatus`](crate::ResponseStatus): a
/// fieldless status is a value, not something to borrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CalendarWriteStatus {
    /// No calendar write is settling.
    Idle,
    /// A create/edit/delete is in flight, or its reconcile is being retried.
    Saving,
    /// The most recent write settled and the local view holds the server's copy.
    Saved,
    /// The change was not saved: nothing reached the server (the calendar is not connected, or
    /// the core refused the change before sending it), or the server refused it.
    NotSaved,
    /// The change may have landed and could not be confirmed.
    Unconfirmed,
}

/// One account in the sidebar switcher: its id, the address and name it sends under, and
/// whether its folder tree is open.
#[derive(uniffi::Record)]
pub struct AccountRow {
    /// The account's id (stable identity, used to select it).
    pub id: String,
    /// The account's email address (display label).
    pub email: String,
    /// The name this account's outgoing mail is sent under; empty when nobody has set one.
    ///
    /// A label, never an identity. Where a row has two lines, the name goes above the
    /// address; where it has one, the address stays, because that is what people recognise
    /// an account by. Empty is the ordinary first-run state and is **not** a gap to fill
    /// with the address (`docs/sending.md`).
    pub name: String,
    /// Whether this account's folder tree is open in the sidebar; render the chevron from
    /// this and change it with `Intent::SetAccountExpanded`. Independent of selection and
    /// persisted across launches; a client that keeps its own copy will disagree with the
    /// other platforms and lose it on restart (`docs/folder-pane.md`).
    pub expanded: bool,
}

/// An immutable mailbox-list snapshot for a host to render.
#[derive(uniffi::Record)]
pub struct MailboxListSnapshot {
    /// The configured accounts, for the sidebar switcher.
    pub accounts: Vec<AccountRow>,
    /// The selected account's id, or `None` for the unified "all inboxes" view.
    pub selected_account: Option<String>,
    /// The selected account's folders (empty in the all-inboxes view).
    ///
    /// **Not what a folder pane renders**; use [`Self::account_folders`], which holds every
    /// account's tree in every view. Rendering this one is what made the pane empty itself on
    /// All Inboxes (`docs/folder-pane.md`).
    pub folders: Vec<FolderRow>,
    /// Every account's sorted folder list: the folder pane's source, populated in every view.
    pub account_folders: Vec<AccountFolderRow>,
    /// Whether the list is showing the **Outbox** rather than mail.
    ///
    /// A client switches its list on this: the rows come from [`Self::outbox`] and
    /// [`Self::rows`] is empty. Not derivable from [`Self::selected_account`] and
    /// [`Self::selected`], which are both `None` here *and* on the unified inbox.
    pub showing_outbox: bool,
    /// Whether the open folder is the account's **Drafts** folder, where a conversation row
    /// resumes its newest draft rather than opening its newest message. Whether a row opens in a
    /// composer is the row's own `draft`, in every folder and search alike. The folder's **role**
    /// decides this, never its name (`docs/drafts.md`).
    pub showing_drafts: bool,
    /// Every account's unsent messages, oldest first: what the pane's **Outbox** row counts,
    /// and what the list shows when [`Self::showing_outbox`] is set.
    ///
    /// Populated in every view, like [`Self::account_folders`], because the row it badges is
    /// on screen whatever else is. **Empty means draw no Outbox row at all**: an Outbox
    /// that only ever says zero is furniture (`docs/folder-pane.md`, rule 6).
    pub outbox: Vec<QueuedRow>,
    /// The badge on the **All Accounts** group's Inbox row: every account's Inbox unread,
    /// summed. `0` shows no badge. The group's own row carries none, as an account's does not.
    pub unified_unread: u32,
    /// Whether the **All Accounts** group's tree is open in the folder pane.
    ///
    /// Render the chevron from this and change it with `Intent::SetUnifiedExpanded`; the
    /// state is the core's and persisted, so a client that keeps its own copy will disagree
    /// with the other platforms and lose it on restart (`docs/folder-pane.md`).
    pub unified_expanded: bool,
    /// The selected folder's key, or `None` for the account's unified all-mail view.
    pub selected: Option<String>,
    /// The mode the rows are grouped in.
    pub mode: ViewMode,
    /// The rows, in display order (newest first), within the selected folder; at most the
    /// visible window (the first `limit` rows; the host grows it with `Intent::ShowMore`).
    pub rows: Vec<SnapshotRow>,
    /// How many rows this view has in all (messages, or conversations in threaded mode), as far as
    /// is known. `rows.len() < total` means more can be shown: dispatch `Intent::ShowMore` near
    /// the end, and at once where the rows do not fill the screen.
    pub total: u64,
    /// Whether `total` was counted. Show the number only then (`docs/folder-pane.md`, rule 39).
    pub total_is_exact: bool,
    /// How far back these results were searched, or `None` when the list is not a search.
    ///
    /// Render it beside the results, with a route to the sync-depth setting: an empty search
    /// that does not say how far it looked reads as "no such message" (`docs/search.md`).
    pub search_horizon: Option<SearchHorizon>,
    /// Why the list has no rows, or `None` whenever it has some (and on a search, which says
    /// how far it looked through `search_horizon` instead).
    ///
    /// Render it in place of the rows, and offer the sync-depth setting on
    /// `OutsideSyncDepth`: the badge beside the folder is the server's count over all time,
    /// so an empty list that does not say why contradicts it (`docs/folder-pane.md`).
    pub empty_reason: Option<EmptyReason>,
    /// Set when the list is one bounded folder whose server holds more than this device does.
    /// Render a notice at the end of the rows, or in their place when there are none, offering
    /// two things: the sync-depth setting, and `Intent::FetchOlderMessages` for this folder
    /// alone (`docs/folder-pane.md`, rule 36).
    pub more_on_server: Option<MoreOnServer>,
    /// How the list is sorted and narrowed. While `filter` is set, show it beside the menu's
    /// button with a way to clear it (`docs/list-view.md`).
    pub list_view: ListView,
    /// The search scopes beside the search field, and the one in force (`docs/search.md`).
    pub search_scopes: SearchScopeMenu,
    /// The filter and sort menu, or `None` where the list offers none (a search, the Outbox).
    pub list_menu: Option<ListViewMenu>,
}

/// A folder the server holds more of than this device does.
#[derive(uniffi::Record)]
pub struct MoreOnServer {
    /// The account the folder belongs to.
    pub account: String,
    /// The folder's key.
    pub folder: String,
    /// How many months back the folder is held now, for the notice's wording.
    pub months: u32,
    /// Whether to offer "fetch older messages"; `false`: only the sync-depth action.
    pub can_fetch_older: bool,
    /// Whether a fetch is running: disable fetching.
    pub fetching: bool,
}

/// Why a mailbox list holds no rows.
///
/// The folder's badge counts what the **server** holds, the list shows what sync depth kept, and
/// these are the two ways those can differ (`docs/folder-pane.md`).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EmptyReason {
    /// Sync depth is all-time, so this device has the whole folder: it really is empty.
    NoMail,
    /// Only the last `months` months were ever downloaded; the server may hold older mail.
    OutsideSyncDepth {
        /// The depth in months, as the sync-depth setting names it.
        months: u32,
    },
    /// No message meets `filter`: say so, and offer to clear it (`docs/list-view.md`).
    Filtered {
        /// The filter in force.
        filter: ListFilter,
    },
}

/// How far back a search looked: the sync depth of the accounts it covered, narrowest first.
///
/// Search reads what is on the device and nothing else, so it finds only what sync depth kept.
#[derive(uniffi::Enum)]
pub enum SearchHorizon {
    /// Every message those accounts hold was searched; none of them bounds its depth.
    AllTime,
    /// Only mail from the last `months` months is on this device, so only that was searched.
    Months {
        /// The depth in months, as the sync-depth setting names it.
        months: u32,
    },
}

/// One mailbox-list row: a single message (flat) or a conversation (threaded).
#[derive(Clone, uniffi::Enum)]
pub enum SnapshotRow {
    /// A single message.
    Flat {
        /// The message row.
        row: FlatRow,
    },
    /// A conversation summary.
    Thread {
        /// The thread row.
        row: ThreadRow,
    },
}

/// A single message row (flat mode).
#[derive(Clone, uniffi::Record)]
pub struct FlatRow {
    /// The id of the account this message belongs to (which inbox it came from, shown in
    /// the unified all-inboxes view).
    pub account: String,
    /// The message's provider key.
    pub key: String,
    /// The subject (empty if none).
    pub subject: String,
    /// The sender's display name, or their email when the header had no name (empty if none).
    pub from: String,
    /// The sender's monogram, colour and photo. Decoration; hide it from assistive
    /// technology; the row already announces the sender.
    pub avatar: Avatar,
    /// The received date, formatted (empty if unknown).
    pub date: String,
    /// Whether the message is unread.
    pub unread: bool,
    /// Whether the message is flagged.
    pub flagged: bool,
    /// Whether the message is a draft, written but not sent: selecting it resumes it in a
    /// composer, in whichever folder or search it is listed (`docs/drafts.md`).
    #[uniffi(default = false)]
    pub draft: bool,
    /// Whether the provider says the message has a non-inline attachment.
    pub has_attachment: bool,
    /// The importance its sender stated: a glyph for high and for low, none for normal.
    pub importance: MessageImportance,
    /// A short body-preview snippet for a two-line list row (empty if none; Microsoft 365 and
    /// JMAP populate it; IMAP does not yet).
    pub preview: String,
    /// The labels the message carries, at most the few a row has room for (`docs/labels.md`).
    #[uniffi(default = [])]
    pub labels: Vec<LabelLook>,
    /// How many more it carries than `labels` shows: draw "+N" when above zero.
    #[uniffi(default = 0)]
    pub more_labels: u32,
}

/// A conversation row (threaded mode): a thread and its summary.
#[derive(Clone, uniffi::Record)]
pub struct ThreadRow {
    /// The id of the account this conversation belongs to.
    pub account: String,
    /// The thread's id.
    pub thread_id: String,
    /// The thread's representative message; its latest **in-scope** message (the newest one that
    /// touches the viewed folder): what a host opens from a thread row, and what the folder lists
    /// and orders the thread by. The owner's own Sent replies filed elsewhere ride in `messages`
    /// for reference but don't become the thread's summary.
    pub latest_key: String,
    /// The representative (latest in-scope) message's subject (empty if none).
    pub subject: String,
    /// The representative message's sender name, or their email when unnamed (empty if none).
    pub latest_from: String,
    /// The sender's monogram, colour and photo. Decoration; hide it from assistive
    /// technology; the row already announces the sender.
    pub avatar: Avatar,
    /// The representative (latest in-scope) message's date, formatted (empty if unknown).
    pub latest_date: String,
    /// How many messages the thread holds.
    pub message_count: u32,
    /// How many of the messages it received are unread; the owner's own are not counted.
    pub unread_count: u32,
    /// Whether any message in the conversation is flagged, which is when its row menu offers to
    /// clear the flag.
    #[uniffi(default = false)]
    pub flagged: bool,
    /// Whether any message in the conversation has a non-inline attachment.
    pub has_attachment: bool,
    /// The conversation's importance: high when any of its messages is, low only when every one
    /// is.
    pub importance: MessageImportance,
    /// A short preview snippet of the representative message's body (empty if none), for a
    /// two-line list row.
    pub preview: String,
    /// The labels the conversation's messages carry, at most the few a row has room for
    /// (`docs/labels.md`).
    #[uniffi(default = [])]
    pub labels: Vec<LabelLook>,
    /// How many more it carries than `labels` shows: draw "+N" when above zero.
    #[uniffi(default = 0)]
    pub more_labels: u32,
    /// Every message on the thread, newest first: the whole conversation (received and the
    /// owner's own Sent replies), so a host can expand the row into a stacked reading view and
    /// open any message. Note the first entry is the newest message overall, which may be an
    /// out-of-folder Sent reply: not necessarily the one at `latest_key` (the latest in-scope
    /// message the summary reflects).
    pub messages: Vec<ThreadMessage>,
}

/// One message within an expanded conversation (threaded mode). A [`ThreadRow`] carries the
/// full, ordered set so a host renders the whole thread: the owner's own Sent replies filed
/// in another folder included, and can open any message for reading by its `key`.
#[derive(Clone, uniffi::Record)]
pub struct ThreadMessage {
    /// The id of the account this message belongs to.
    pub account: String,
    /// The message's provider key (stable identity; what a host opens for reading).
    pub key: String,
    /// The sender's display name, or their email when the header had no name (empty if none).
    pub from: String,
    /// The sender's monogram, colour and photo. Decoration; hide it from assistive
    /// technology; the row already announces the sender.
    pub avatar: Avatar,
    /// The message's date, formatted (empty if unknown).
    pub date: String,
    /// A short preview snippet for the collapsed card (empty if none).
    pub preview: String,
    /// Whether the message is unread.
    pub unread: bool,
    /// Whether the message is flagged.
    #[uniffi(default = false)]
    pub flagged: bool,
    /// Whether the account owner sent this message (drives the "Sent" badge). Never a draft.
    pub outgoing: bool,
    /// Whether the message is a draft, written but not sent (drives the "Draft" badge).
    pub draft: bool,
    /// Whether the message has a non-inline attachment.
    pub has_attachment: bool,
    /// The importance its sender stated.
    pub importance: MessageImportance,
    /// The labels the message carries, at most the few a row has room for (`docs/labels.md`).
    #[uniffi(default = [])]
    pub labels: Vec<LabelLook>,
    /// How many more it carries than `labels` shows: draw "+N" when above zero.
    #[uniffi(default = 0)]
    pub more_labels: u32,
}
