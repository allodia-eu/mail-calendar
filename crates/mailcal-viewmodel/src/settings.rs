//! The settings view-model: the active display timezone and any pending change.
//!
//! Unlike the mail/calendar snapshots, this projects the host app's own preference
//! state (not engine domain types): which zone the agenda is shown in, and, when the
//! device reports a different OS zone: the zone the host should prompt the user to
//! switch to. The product-core ([`mailcal_app`](../mailcal_app/index.html)) owns the
//! state machine; this is the immutable view of it a host renders.

use crate::FolderRole;

/// An immutable snapshot of the display-timezone setting for a host to render.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeZoneSnapshot {
    /// The active display zone's IANA id (e.g. `Europe/Amsterdam`); what the agenda
    /// is ordered and localised in.
    pub active: String,
    /// A different zone the device most recently reported, awaiting the user's choice
    /// to adopt or dismiss it; `None` when the device matches the active zone. A host
    /// renders this as a "your timezone changed; update?" prompt.
    pub pending_device: Option<String>,
}

/// The default reply/forward quote style, as the host renders it in settings. Mirrors the
/// persisted `mailcal_account::QuoteStyle`, kept here so the view-model crate stays free of
/// an account-layer dependency. The host shows it as the default in app settings and seeds a
/// new reply with it (overridable per message in the composer when the user has turned that
/// on; see [`QuoteSettings::per_message`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuoteStyleKind {
    /// Indent the original in a blockquote under a one-line "On … wrote:" attribution.
    #[default]
    Indented,
    /// Divide the original off with a rule and a labelled `From:/Sent:/To:/Subject:` block.
    LineAndHeader,
}

/// An immutable snapshot of the reply/forward quoting settings for a host to render: the
/// app-level default style, and whether the composer offers a per-message override of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QuoteSettings {
    /// The style a new reply or forward is seeded with.
    pub style: QuoteStyleKind,
    /// Whether the composer shows the style picker at all. Off by default: a reply just uses
    /// [`QuoteSettings::style`]. A host must not show the composer picker when this is false.
    pub per_message: bool,
}

/// Settings → Composing's default send account: which account a new message is written from
/// when no mailbox on screen names one. Only accounts used for mail are in it, and the account it
/// names is the one a new message would actually come from, so a stored choice that no longer
/// names one of them reads as the first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendAccountSetting {
    /// No account is used for mail.
    NoAccount,
    /// One account is used for mail, so there is nothing to choose: it sends everything.
    Only {
        /// Its address.
        email: String,
    },
    /// Two or more accounts are used for mail, and the person picks one.
    Choose {
        /// Every account used for mail, in the order the host stored them.
        accounts: Vec<SendAccountOption>,
        /// The id of the one a new message is written from.
        selected: String,
    },
}

/// One account [`SendAccountSetting::Choose`] offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendAccountOption {
    /// The account's id, what `SetDefaultSendAccount` stores.
    pub id: String,
    /// Its address, which is what Settings shows.
    pub email: String,
}

/// What a swipe across a message row does, as the host renders it in settings. Mirrors the
/// persisted `mailcal_account::SwipeAction`, kept here so the view-model crate stays free of an
/// account-layer dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SwipeActionKind {
    /// Move the message to the account's Trash folder (recoverable).
    #[default]
    Delete,
    /// Move the message to the account's Archive folder.
    Archive,
    /// Flag (star) the message, leaving it in the list.
    Star,
}

/// Which swipe a [`SwipeActionKind`] is bound to: the two independently configurable
/// directions of a message row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwipeDirection {
    /// Swiping the row leftwards (toward the start edge).
    Left,
    /// Swiping the row rightwards (toward the end edge).
    Right,
}

/// An immutable snapshot of the per-direction swipe actions for a host to render, and to decide
/// what a completed swipe does. Both directions default to [`SwipeActionKind::Delete`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SwipeSettings {
    /// What a leftward swipe does.
    pub left: SwipeActionKind,
    /// What a rightward swipe does.
    pub right: SwipeActionKind,
}

/// How an account receives new mail, as the host renders it. Mirrors the persisted
/// `mailcal_account::SyncStrategy`, kept here so the view-model crate stays free of an
/// account-layer dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStrategyKind {
    /// Receive mail as it arrives (offered only where [`AccountSyncRow::push_scope`] is not
    /// [`PushScope::None`]).
    Push,
    /// Check for new mail on a timer ([`AccountSyncRow::poll_interval_mins`]).
    Poll,
}

/// What an account's push is switched on: the one place that says how a client draws it.
/// Decided per account by the core (`mailcal_app::App::sync_settings`); a client draws by this
/// shape, never by the account's protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushScope {
    /// The server offers no push; the account checks on a timer.
    None,
    /// Push is switched on per folder, one standing connection each, at most `limit` folders.
    PerFolder {
        /// The most folders the account may watch.
        limit: u8,
    },
    /// Push is one switch for the whole account: the server announces changes to every folder.
    Account,
}

/// One folder of an account, with whether it is subscribed for push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncFolderRow {
    /// The mailbox's provider key.
    pub key: String,
    /// The folder's **server** name, with the folders it sits inside ahead of it
    /// (`Clients / Acme`): this list is flat, so the nesting has nowhere else to go. A client
    /// shows its own word for a role-bearing folder (`docs/folder-pane.md` rule 12), and those
    /// are never nested, so this list still reads the same as the folder pane.
    pub name: String,
    /// The folder's special role, or `None` for an ordinary custom folder: the same value
    /// [`FolderRow::role`](crate::FolderRow) carries, and for the same reason: it is what picks
    /// the label and the icon, never a test on the name.
    pub role: Option<FolderRole>,
    /// Whether this folder is watched for push (meaningful only under
    /// [`SyncStrategyKind::Push`]).
    pub subscribed: bool,
}

/// One account's synchronisation-behaviour row for the settings screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSyncRow {
    /// The account's id (passed back to the setters).
    pub account_id: String,
    /// The account's email address (display label).
    pub email: String,
    /// The name this account's outgoing mail is sent under; empty when nobody has set one.
    /// The value the card's "your name" field shows.
    pub sender_name: String,
    /// Whether the card may offer to **change** that name.
    ///
    /// `false` where the provider holds the name and the account holder cannot change it (a
    /// Microsoft mailbox takes it from the organisation's directory): show the name, leave out
    /// the field. Carried on the row rather than asked per account, so a settings screen draws
    /// itself from one snapshot (`docs/sending.md`).
    pub sender_name_editable: bool,
    /// What the account's push is switched on; where it is [`PushScope::None`] a client offers
    /// no "receive emails as they come in" option.
    pub push_scope: PushScope,
    /// The strategy currently in effect for the account.
    pub strategy: SyncStrategyKind,
    /// The poll interval in minutes (one of [`SyncSettingsSnapshot::poll_intervals`]).
    pub poll_interval_mins: u16,
    /// How far back this account syncs mail, as a month count (`0` = all mail); one of
    /// [`SyncSettingsSnapshot::sync_depths`]. Per-account: an account without its own override
    /// shows the product default here.
    pub sync_depth_months: u16,
    /// The largest message this account downloads in full during the background body warm, as a
    /// megabyte count (`0` = no limit); one of [`SyncSettingsSnapshot::message_size_limits_mb`].
    /// Per-account: an account without its own override shows the product default here, which
    /// differs between a computer and a phone.
    pub message_size_limit_mb: u16,
    /// Whether the maximum number of push folders is already subscribed: the signal for
    /// a client to disable further (unchecked) folder toggles. Only under
    /// [`PushScope::PerFolder`].
    pub at_push_limit: bool,
    /// Every folder of the account, with its push-subscription state; empty unless the scope is
    /// [`PushScope::PerFolder`].
    pub folders: Vec<SyncFolderRow>,
}

/// An immutable snapshot of the per-account synchronisation-behaviour settings for a host
/// to render; one [`AccountSyncRow`] per configured account, plus the shared limits a
/// client uses to build its pickers without hardcoding them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncSettingsSnapshot {
    /// One row per configured account.
    pub accounts: Vec<AccountSyncRow>,
    /// The selectable poll intervals in minutes, in display order.
    pub poll_intervals: Vec<u16>,
    /// The selectable per-account sync-depth options as month counts, in display order
    /// (`0` = all mail): a client builds its fetch-depth picker from this.
    pub sync_depths: Vec<u16>,
    /// The selectable per-account message-size options as megabyte counts, in display order
    /// (`0` = no limit): a client builds its message-size picker from this.
    pub message_size_limits_mb: Vec<u16>,
}

/// Settings → Advanced's reset of the local database, as the core runs it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResetStatus {
    /// A reset is running: the cache is being cleared, mail downloaded again or the database
    /// compacted. Another is not started meanwhile.
    pub running: bool,
    /// What the last reset came to, until the next one starts.
    pub outcome: Option<ResetOutcome>,
}

/// What a reset of the local database came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetOutcome {
    /// The cache was cleared and mail downloaded again from every account that could be reached.
    Done,
    /// The local database could not be cleared, so nothing was downloaded again and the mail on
    /// this device is as it was.
    Failed,
}

/// One account, as the MCP settings panel lists it: who it is, and whether the user has exposed
/// it to assistants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpAccountRow {
    /// The account's id (passed back to the setter).
    pub account_id: String,
    /// The account's email address (display label).
    pub email: String,
    /// Whether an MCP client may see and act on this account. **False by default**; turning the
    /// server on exposes nothing until the user ticks an account.
    pub exposed: bool,
}

/// The person's decisions behind the local MCP server (AI assistant access). What the listener
/// is doing and where it listens are the binding layer's, which builds Settings' panel from both.
///
/// Four booleans because the panel has four independent switches; grouping them into an enum
/// would lose combinations the user can actually set (on, one account, direct send on, guard
/// off).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct McpSettings {
    /// Whether the local server is on. Off by default.
    pub enabled: bool,
    /// Every account used for mail, with whether it is exposed.
    pub accounts: Vec<McpAccountRow>,
    /// Whether an assistant may send mail directly, with no human review. Off by default; with
    /// it off the send tool does not exist at all.
    pub allow_direct_send: bool,
    /// Whether a direct send is restricted to people the user already emails. On by default.
    pub require_known_recipient: bool,
}

/// What a build can do about becoming the OS's default mail app.
///
/// A property of the **build**, not of the platform: a Developer ID macOS app may set the
/// handler itself, while the same source built for the Mac App Store may not, because the
/// sandbox refuses the call. So a host reports what it can actually do rather than naming its
/// operating system, and the core decides whether there is anything worth offering. See
/// `docs/os-integration.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DefaultMailAppSupport {
    /// The app can set itself as the handler; the OS asks the user to confirm.
    SetDirectly,
    /// The app can only open the OS's own settings at the right page, and the user changes it
    /// there. Windows and iOS/iPadOS both work this way by design.
    OpenSettings,
    /// Neither is possible, so nothing is offered.
    #[default]
    Unsupported,
}

/// What the user did with the one-time offer to make this the default mail app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultMailAppOutcome {
    /// They took it: the handler was set, or the OS's settings were opened for them.
    Accepted,
    /// They turned it down, or closed it without answering. Both end the offer, because an
    /// unanswered prompt is not permission to ask again.
    Declined,
}
