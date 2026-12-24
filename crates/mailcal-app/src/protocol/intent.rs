//! The [`Intent`] enum: the single inbound channel of the unidirectional loop.
//!
//! Split from [`super`] (the surfaces, the observer and the small records an intent carries)
//! to keep each file under the 500-line limit, nothing about the enum changed in the move.

use engine_api::{AccountId, LabelId};
use mailcal_composer::ComposerDocument;
use mailcal_rules::{ListFilter, ListSort, QuoteStyleKind, SwipeActionKind, SwipeDirection};
use mailcal_viewmodel::ViewMode;

// Named only by intra-doc links below, which rustdoc resolves against this module's scope.
#[allow(unused_imports, reason = "named by intra-doc links on the variants")]
use super::Surface;
use super::{
    BulkAction, ComposerBlob, ContactsIntent, DraftsIntent, EventIntent, FolderIntent,
    OutboxIntent, SearchScope,
};
use crate::{
    CompositionId, ReaderId,
    invitations_rsvp::InvitationResponse,
    reference::{FolderRef, MessageRef, RowRef, ThreadRef},
};

/// A host intent: the single inbound channel of the unidirectional loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    /// Sync the account's mail (every connected folder) and refresh the mailbox-list
    /// snapshot.
    RefreshMail,
    /// Switch the mailbox list between a flat and a threaded view.
    SetViewMode(ViewMode),
    /// Order the list on screen, for as long as the app runs (`docs/list-view.md`). A client
    /// sends what the chosen item of
    /// [`MailboxListSnapshot::list_menu`](mailcal_viewmodel::MailboxListSnapshot) carries.
    SetListSort(ListSort),
    /// Narrow the list on screen to one filter, or show all of it again (`None`). The filter is
    /// forgotten as soon as another list shows (`docs/list-view.md`).
    SetListFilter(Option<ListFilter>),
    /// Show full-text search results for a query (newest first), or clear search (`None`)
    /// to return to the folder view. Clearing also resets the scope to its default, so the
    /// next search does not inherit the last one's narrowing. What a client sends as the person
    /// types, after its debounce.
    Search(Option<String>),
    /// Search for a query the person meant, now, and remember it among the recent searches: one
    /// they pressed Enter on, picked from the recent searches, or sent from the search form.
    SubmitSearch(String),
    /// Take a query off the recent searches.
    ForgetSearch(String),
    /// Narrow or widen search to a [`SearchScope`], kept until search is left. Independent of
    /// the query, so moving the filter re-projects without retyping.
    SetSearchScope(SearchScope),
    /// Show one account's folders (by account id), or the unified "all inboxes" view
    /// (`None`). Resets the selected folder.
    SelectAccount(Option<String>),
    /// Open or shut one account's folder tree in the sidebar, and remember it across launches.
    ///
    /// Deliberately **not** navigation: it changes neither the selected account nor the
    /// selected folder, so any number of trees can be open at once and moving to All Inboxes,
    /// the calendar or contacts leaves them all as they were. A client renders the chevron from
    /// [`AccountRow::expanded`](mailcal_viewmodel::AccountRow) and never keeps its own copy
    /// (`docs/folder-pane.md`).
    SetAccountExpanded {
        /// The account whose tree to open or shut.
        account: String,
        /// Whether the tree is open.
        expanded: bool,
    },
    /// Open or shut the **All Accounts** group's tree, and remember it across launches. One more
    /// tree in the pane, under [`Intent::SetAccountExpanded`]'s rules; its row navigates nowhere,
    /// so this is the only thing activating it does.
    SetUnifiedExpanded {
        /// Whether the group's tree is open.
        expanded: bool,
    },
    /// Open or shut the folders filed inside one folder, and remember it across launches. An
    /// account's tree and a folder's are the same thing one level down, so this follows
    /// [`Intent::SetAccountExpanded`]'s rules: not navigation, independent of what is selected,
    /// and the core's to remember. A [`FolderRef`] for [`Intent::SelectFolder`]'s reason.
    SetFolderExpanded {
        /// The folder whose own sub-folders to show or hide, bound to its owning account.
        folder: FolderRef,
        /// Whether the folders inside it are showing.
        expanded: bool,
    },
    /// Show one folder's mail. A [`FolderRef`], never a bare key: a key is unique only within
    /// its account, and there is no folder-only form (`docs/folder-pane.md`, rule 14). An
    /// account's own all-mail view is [`Intent::SelectAccount`].
    SelectFolder {
        /// The folder to show, bound to its owning account.
        folder: FolderRef,
    },
    /// Hold one folder one step further back than its account's sync depth, and fetch what that
    /// adds: the "fetch older messages" action of the notice a folder's list shows when the
    /// server holds more (`docs/folder-pane.md`, rule 36). The account's depth is untouched.
    FetchOlderMessages {
        /// The folder to hold further back, bound to its owning account.
        folder: FolderRef,
    },
    /// Grow the visible mailbox-list window by one page: the host dispatches this as it
    /// scrolls toward the end of the list, so only the rows in view are built and crossed
    /// the FFI. Any navigation that changes the list (select account/folder, search, switch
    /// view mode) resets the window to the first page.
    ShowMore,
    /// Open a message for reading: fetch + cache its raw source, extract and sanitise the body,
    /// and publish it to `reader`'s slot as the [`Surface::Reading`] snapshot. A desktop has more
    /// than one reader, each on its own message (`docs/reading-window.md`); nothing else about the
    /// open differs between them.
    OpenMessage {
        /// Which viewer the body is for: the pane, or one detached reading window.
        reader: ReaderId,
        /// The message to open; account and provider key bound together, so a key two
        /// accounts share resolves within the right one.
        message: MessageRef,
    },
    /// Send a plain-text message through the durable outbox, then refresh.
    SubmitMail {
        /// The recipient address.
        to: String,
        /// The subject line.
        subject: String,
        /// The plain-text body.
        body: String,
    },
    /// Send a rich composer document through the durable outbox, resolving local
    /// composer blob handles to attachment bytes before submission.
    SubmitRichMail {
        /// The account to send **from**: the composer's From dropdown. `None` derives it: the
        /// selected account, else the app-level default send account, else the first configured
        /// one. An account that isn't configured fails the send rather than substituting another.
        from: Option<AccountId>,
        /// The `To` recipients: a comma-separated address list the user entered.
        to: String,
        /// The `Cc` recipients: a comma-separated address list (may be empty).
        cc: String,
        /// The `Bcc` recipients: a comma-separated address list (may be empty);
        /// delivered but hidden from the other recipients.
        bcc: String,
        /// The subject line.
        subject: String,
        /// The shared composer document.
        document: ComposerDocument,
        /// Host-resolved bytes for every attachment handle referenced by `document`.
        blobs: Vec<ComposerBlob>,
        /// The composer this was written in, when it had one that may have saved a draft
        /// (`docs/drafts.md`): an accepted send takes that stored copy out of Drafts.
        composition: Option<CompositionId>,
    },
    /// Sync the account's calendar(s) and refresh the agenda snapshot.
    RefreshCalendar,
    /// Everything the contacts surface asks for: refresh, search, create and edit
    /// ([`ContactsIntent`]).
    ///
    /// One variant rather than four, because contacts are the one family here with a surface,
    /// a write path and a privacy rule of their own, and because this enum is at the 500-line
    /// limit: the next intent added to it has to displace something, and a family that reads
    /// as a unit is what should go.
    Contacts(ContactsIntent),
    /// Mark a message read (`read = true`) or unread (`read = false`), by key.
    MarkRead {
        /// The message to mark; its account and provider key bound together.
        message: MessageRef,
        /// Whether to mark it read.
        read: bool,
    },
    /// Flag (`flagged = true`) or unflag a message, by key.
    SetFlagged {
        /// The message to flag; its account and provider key bound together.
        message: MessageRef,
        /// Whether to flag it.
        flagged: bool,
    },
    /// Put labels on every message `rows` stand for and take labels off them
    /// (`docs/labels.md`, "Applying"): a message row is itself, a conversation row every message
    /// on it. A label in both sets is taken off. Rows of one account, as the picker offers
    /// them; a label of another axis than the account keeps its labels on is left out.
    SetLabels {
        /// The rows, in list order.
        rows: Vec<RowRef>,
        /// The labels to put on.
        add: Vec<LabelId>,
        /// The labels to take off.
        remove: Vec<LabelId>,
    },
    /// Search for the mail carrying `label` in `account` (`docs/search.md`, rule 15): what a press
    /// on a label in a row or a header asks for. The account's whole mailbox without its Trash,
    /// whichever folder was open; the search then behaves as any other.
    SearchLabel {
        /// The account the label belongs to.
        account: AccountId,
        /// The label.
        label: LabelId,
    },
    /// Make a label called `name` on the rows' account and put it on every message `rows` stand
    /// for: what the picker's New label does. A name an existing label has is that label,
    /// applied. A name the account refuses changes nothing.
    NewLabelOn {
        /// The rows, in list order; of one account.
        rows: Vec<RowRef>,
        /// The name the person typed.
        name: String,
    },
    /// Delete a message (move it to Trash; recoverable).
    Delete {
        /// The message to delete; its account and provider key bound together.
        message: MessageRef,
    },
    /// **Permanently** delete a message (irreversible: not a Trash move).
    PermanentlyDelete {
        /// The message to delete; its account and provider key bound together.
        message: MessageRef,
    },
    /// Archive a message; move it to **its account's** Archive folder (resolved by role).
    /// A no-op when the account has no Archive folder.
    Archive {
        /// The message to archive; its account and provider key bound together.
        message: MessageRef,
    },
    /// Archive a whole conversation; move **every** message on the thread to the account's
    /// Archive folder **except** those filed in the Sent folder and its drafts, which stay where
    /// they are (so reopening the thread from Archive still shows both the received messages and
    /// the owner's own Sent replies, which the view-model gathers across folders). A no-op when
    /// the account has no Archive folder or the thread has no archivable message.
    ArchiveThread {
        /// The conversation to archive; its account and thread id bound together.
        thread: ThreadRef,
    },
    /// Apply one action to **every** selected row at once: the list's multi-selection acting as
    /// one command (`docs/list-selection.md`).
    ///
    /// Not a loop over the single-row intents, and that is the whole point of the variant. Each
    /// of those re-syncs the account it touched, so fifty of them would be fifty account-wide
    /// syncs against the user's own server; this hides every affected row in one go, applies the
    /// writes, and syncs each account **once** at the end. A row the provider refuses comes back
    /// on its own, leaving the rest of the batch applied.
    ///
    /// A conversation row reaches the members `docs/row-actions.md` says it does: marking read
    /// reaches what was received, Flag the newest received message, Unflag every flagged one,
    /// and a move (archive, trash, permanent delete) the whole thread except its Sent copies and
    /// drafts, on the rule [`Intent::ArchiveThread`](Self::ArchiveThread) follows. A message row
    /// reaches itself.
    ActOnSelection {
        /// The selected rows, in list order; they may span accounts.
        rows: Vec<RowRef>,
        /// What to do to them.
        action: BulkAction,
    },
    /// Mark a message as spam; **report** it as junk to its account's provider, which files it
    /// under Junk (RFC 6154 `\Junk` role, conventional-name fallback) *and* trains its filter;
    /// one that cannot be told still gets it filed. A no-op with no resolvable Junk folder.
    MarkAsSpam {
        /// The message to mark as spam; its account and provider key bound together.
        message: MessageRef,
    },
    /// Mark a message as not spam; report it as not-junk, filing it back in **its account's**
    /// Inbox (RFC 6154 `\Inbox` role) and telling the provider it had this one wrong. A no-op
    /// with no resolvable Inbox.
    MarkAsNotSpam {
        /// The message to un-spam; its account and provider key bound together.
        message: MessageRef,
    },
    /// A write to a calendar event: create, edit, drag or delete it ([`EventIntent`]), then
    /// refresh the agenda.
    Events(EventIntent),
    /// Answer the invitation the open message carries, then refresh the calendar **and** the
    /// reading view.
    ///
    /// Named by the **message**, not by an event: the address the answer goes out as is the
    /// one the invitation matched, which on an aliased account is not the account's primary
    /// identity, and only the core can work that out (`docs/invitations.md` §4). A client
    /// that named the event would have to know the alias rule too.
    ///
    /// `comment` and `notify_organizer` are Outlook's "optional message" and "Email
    /// organiser" tick, and **a client may only offer them when the card says so**
    /// (`InvitationCard::can_comment` / `can_choose_notify`). Both are refused rather than
    /// dropped by a transport that cannot honour them, so sending one unasked is an error,
    /// not a silent no-op.
    ///
    /// Rides the same inline-await write path as the other calendar writes, its outcome
    /// surfaced through [`CalendarWriteStatus`](crate::CalendarWriteStatus). Not durable
    /// offline yet.
    RespondToInvitation {
        /// The message carrying the invitation; its account and provider key bound together.
        message: MessageRef,
        /// Accept, tentative, or decline.
        response: InvitationResponse,
        /// An optional note for the organiser. `None`, or blank, sends none.
        comment: Option<String>,
        /// Whether the organiser is told. `true` is the RFC 5546 default: an invitation asks
        /// for a reply, so answering sends one.
        notify_organizer: bool,
        /// The localised subject for the reply **this core sends itself**, e.g. "Accepted:
        /// Sprint planning". Used only on the client-iMIP route; ignored where the calendar
        /// server sends the reply, since then no message of ours exists to put it on.
        ///
        /// It comes from the client because the core has no locale (`AGENTS.md` →
        /// "Localisation is client-side"), and this is copy a stranger reads in their inbox.
        /// `None` falls back to `Re: <the invitation's own subject>`; deliberately not an
        /// English "Accepted: …", which would be a worse answer than quoting the organiser's
        /// own words back at them.
        reply_subject: Option<String>,
    },
    /// Answer the question raised when a calendar server reported it could not deliver a
    /// reply (`Surface::InvitationReply`): send the reply as email ourselves, or don't, and
    /// optionally stop asking for this account.
    ///
    /// Carries no handle on the meeting. The prompt the core is holding names it, and the send
    /// re-derives the whole reply from the message, so a client cannot answer a question the
    /// core is no longer asking, and two clicks cannot send two replies.
    AnswerReplyPrompt {
        /// Whether to email the organiser. `false` dismisses the question, leaving the RSVP
        /// stored (it was never in doubt) and the organiser untold.
        send: bool,
        /// Whether this becomes the account's standing answer, so a server that fails every
        /// reply asks once instead of at every meeting. `false` asks again next time.
        remember: bool,
        /// The localised subject for the reply, on the same terms as
        /// [`RespondToInvitation::reply_subject`](Self::RespondToInvitation): the core has no
        /// locale, and this is copy a stranger reads in their inbox.
        reply_subject: Option<String>,
    },
    /// File the Sent copy of a message delivered without one ([`Surface::UnfiledCopy`]).
    /// **Sends nothing.** Carries no handle on the message: the core holds the one it is
    /// asking about, so a double-tap cannot file two copies.
    RetryUnfiledCopy,
    /// Dismiss the "your copy is not in Sent" question without filing it. The message stays
    /// sent either way.
    DismissUnfiledCopy,
    /// Report whether the device currently has network connectivity (from the host's OS
    /// reachability API). The host dispatches this on launch and whenever reachability
    /// changes. Going offline stops the app attempting network syncs (and shows a banner);
    /// coming back online triggers a refresh so mail catches up and dead connections heal.
    ReportNetworkReachable(bool),
    /// Report that the device has just woken from sleep, where the host's monotonic clock does
    /// not stop for it; a pass that failed across the sleep counts for nothing.
    ReportDeviceWoke,
    /// An action on the Outbox: show it, or act on one queued send.
    ///
    /// Its own family for the reason [`Contacts`](Self::Contacts) is one: a surface with a
    /// list and actions nothing else has, because no other row names a message no server
    /// has yet.
    Outbox(OutboxIntent),
    /// What a composer asks for its unfinished message: save it to the server, discard the
    /// stored copy, or close without touching it ([`DraftsIntent`], `docs/drafts.md`).
    ///
    /// A family: this enum is at its line limit, and only these three name a composition.
    Drafts(DraftsIntent),
    /// A change to an account's folder tree ([`FolderIntent`], `docs/folder-pane.md`).
    Folders(FolderIntent),
    /// The host's composer now holds the message [`Surface::ComposeRequest`] offered, so the
    /// request is answered and must not be offered again.
    ///
    /// The host's acknowledgement, not a cancellation: the message is already out of the
    /// outbox by the time the request exists, so nothing is lost by clearing it and the
    /// request would otherwise reappear on every relaunch.
    ///
    /// [`Surface::ComposeRequest`]: crate::Surface::ComposeRequest
    DismissComposeRequest,
    /// Report the device's current OS timezone (an IANA id). The host dispatches this
    /// on launch and whenever the OS signals a zone change; the app adopts it on first
    /// boot, else raises a pending change for the user to accept or dismiss when it
    /// differs from the active zone.
    ReportDeviceTimeZone(String),
    /// Set the active display timezone explicitly via the selector (an IANA id). Clears
    /// any pending device-zone change and re-orders the agenda.
    SetTimeZone(String),
    /// Adopt the pending device timezone: the user accepted the change prompt.
    AcceptTimeZoneChange,
    /// Dismiss the pending device timezone; keep the current zone.
    DismissTimeZoneChange,
    /// Set the persisted default reply/forward quote style. The host seeds a new reply's
    /// composer with this style; signals [`Surface::Settings`].
    SetQuoteStyle(QuoteStyleKind),
    /// Set whether the composer offers a per-message quote-style override. Off by default: a
    /// reply or forward silently uses the app default and shows no picker. Signals
    /// [`Surface::Settings`].
    SetQuoteStylePerMessage(bool),
    /// Set the persisted **default send account**: the account a new message composes from in
    /// the unified all-inboxes view, where no selected mailbox scopes the choice. `None` clears
    /// it (falling back to the first account used for mail); signals [`Surface::Settings`].
    SetDefaultSendAccount(Option<String>),
    /// Set the name one account's outgoing mail is sent under: the `Name` in
    /// `Name <address>`. An empty name clears it and the account sends as a bare address.
    ///
    /// Sanitised on store, so a pasted newline can never become a second header. Where the
    /// provider lets the account holder set its own copy (JMAP, Gmail), the change is pushed
    /// there too, best-effort: the value stored here is the one this device sends under
    /// either way (`docs/sending.md`). Signals [`Surface::Settings`].
    SetAccountSenderName {
        /// The account whose sender name to set.
        account: String,
        /// The name to send under; empty clears it.
        name: String,
    },
    /// Settings → Advanced's reset: clears the local cache of every account (the outbox is
    /// kept), downloads mail again and compacts the database. One at a time: asked again while
    /// one runs, it is dropped. Signals [`Surface::Settings`] as it starts and as it ends, with
    /// what it came to in [`App::reset_status`](crate::App::reset_status).
    ResetDatabase,
    /// Set what one swipe direction does to a message row (Trash / Archive / Star). The two
    /// directions are configured independently; signals [`Surface::Settings`].
    SetSwipeAction {
        /// Which swipe to bind.
        direction: SwipeDirection,
        /// What that swipe does.
        action: SwipeActionKind,
    },
}
