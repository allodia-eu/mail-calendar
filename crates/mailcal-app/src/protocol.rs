//! The host-facing protocol of the unidirectional loop: the [`Surface`]s a host
//! observes, the [`AppObserver`] it implements to learn one changed, and the
//! [`Intent`] it dispatches. Split out of `lib.rs` to keep it under the 500-line
//! limit; these are the pure types the [`crate::App`] runtime drives.

use mailcal_composer::DraftBlobHandle;

// The two terminal-state enums a host renders: the send hint and the calendar write hint;
// and the intent enum itself. Their own files so this one stays under the 500-line limit;
// `lib.rs` re-exports every half, so the split is invisible to a host.
mod intent;
mod intent_contacts;
mod intent_drafts;
mod intent_events;
mod intent_folders;
mod intent_outbox;
mod status;

pub use intent::Intent;
pub use intent_contacts::ContactsIntent;
pub use intent_drafts::{CompositionId, DraftsIntent};
pub use intent_events::EventIntent;
pub use intent_folders::FolderIntent;
pub use intent_outbox::OutboxIntent;
pub use status::{CalendarWriteStatus, ContactWriteStatus, DraftStatus, SendStatus};

/// A surface a host observes and pulls an immutable snapshot for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// The mailbox/message list.
    MailboxList,
    /// The calendar agenda.
    Calendar,
    /// The settings surface; currently the active display timezone and any pending
    /// device-zone change the host prompts on.
    Settings,
    /// What the person's other devices have to say (pulled via the binding's
    /// `allodia_devices`): a pass starting or ending, which moves nothing else a host draws.
    OtherDevices,
    /// An account's page and what runs on it (pulled via the binding's `account_page`,
    /// `browser_sign_in` and the notices a change leaves): a change starting, waiting or ending,
    /// an answer the page asked a server for, a browser sign-in moving, and a setting only the
    /// page draws (how the account's mail arrives and how much of it is kept). What a change stores
    /// and something outside the page reads raises [`Self::Settings`] besides, so this one moves
    /// nothing else a host draws.
    AccountPage,
    /// The signature library and each account's two signatures (pulled via `App::signatures`):
    /// a signature saved or deleted, a change to them starting or ending, and an account's
    /// assignment changing. Drawn in Settings → Signatures and by the composer's picker.
    Signatures,
    /// Settings → Writing style and the learning flow (`docs/ai.md`): the library or a slot
    /// changing, learning starting, moving or ending, and whether the feature is offered.
    WritingStyle,
    /// Settings → Rules and its editor (pulled via `App::rules_page` and `App::rule_editor`;
    /// `docs/mail-rules.md`): an account asked whether it offers rules, its rules read, the
    /// editor opening, changing or closing, and a change starting or ending.
    Rules,
    /// Settings → Automatic replies (pulled via `App::automatic_replies_page`;
    /// `docs/automatic-replies.md`): an account's reply read, the form changing, and a change
    /// starting or ending.
    AutomaticReplies,
    /// The scheduling assistant beside an open event editor (pulled via `App::scheduling_grid`
    /// and `App::scheduling_rooms`): an ask starting, an answer arriving, the editor's time or
    /// people changing, and the session opening or closing.
    Scheduling,
    /// Draft a reply in each composer (`docs/ai.md`): a draft starting, arriving, failing or
    /// stopping, and whether the feature is offered.
    ReplyDraft,
    /// The own endpoint's form (`docs/ai.md`): a save or a removal starting or ending, and whether
    /// the feature is offered.
    AiEndpoint,
    /// The Allodia account's card (pulled via the binding's `allodia_card`): its sign-in or
    /// sign-out moving, or the service refusing the stored sign-in. Drawn in Settings and on the
    /// first-run card, and nowhere else.
    Allodia,
    /// The reading view: the open message's fetched, sanitised body.
    Reading,
    /// The outgoing-send status; drives the composer's "sending…" → "sent" hint.
    Sending,
    /// Background mail-download progress; drives a "downloading Y of X" bar while a
    /// sync is running (the snapshot is pulled via `App::sync_progress`).
    SyncProgress,
    /// Connectivity; whether the device is offline and which accounts can't reach their
    /// server (the snapshot is pulled via `App::connectivity`); drives the offline banner
    /// and per-account outage badges.
    Connectivity,
    /// Calendar write status: the outcome of the most recent create/edit/delete (pulled
    /// via `App::calendar_write_status`); drives a small in-calendar spinner while a write
    /// is settling and a warning icon when its reconcile could not be confirmed.
    CalendarStatus,
    /// The contacts list: the unified people snapshot (pulled via `App::contacts`).
    /// Signalled after a contacts sync and after a search narrows the list.
    Contacts,
    /// Contact write status: the outcome of the most recent create or edit (pulled via
    /// `App::contact_write_status`); drives the editor's "saving…" state and the message a
    /// refused or unconfirmed write earns.
    ContactsStatus,
    /// A pending question about an invitation reply the calendar server could not deliver
    /// (pulled via `App::reply_prompt`); drives the modal that offers to email the organiser
    /// ourselves. `None` means there is nothing to ask.
    InvitationReply,
    /// A message that was sent but whose copy is not in the account's Sent folder (pulled via
    /// `App::unfiled_copy`); drives the modal that offers to file it. Unlike
    /// [`Self::Sending`] this does **not** auto-clear: it is a standing question, and the
    /// user answers it by retrying or dismissing.
    UnfiledCopy,
    /// A queued send the user asked to edit, waiting to be opened in the host's composer
    /// (pulled via `App::compose_request`). Like [`Self::UnfiledCopy`] it does **not**
    /// auto-clear: the message has already left the outbox, so this request is the only
    /// copy of it, and the host clears it once the composer holds it.
    ComposeRequest,
    /// Draft save status: how the most recent save of the message being composed ended
    /// (pulled via `App::draft_status`); drives the composer's quiet "saved" hint.
    ///
    /// Its own surface rather than a state of [`Self::Sending`], because the two are on
    /// screen at the same time and mean opposite things: a composer can be saving a draft
    /// while an earlier message is still going out.
    DraftStatus,
    /// The notices a host draws (`docs/notices.md`), assembled above this crate from
    /// [`Self::Connectivity`] and the facts signalled here: today the refused folder change
    /// ([`crate::App::folder_notice`]).
    Notices,
}

/// A host implements this to learn a [`Surface`] changed, then pulls its snapshot.
///
/// Implementations must be cheap and non-blocking (e.g. hop to the UI thread and
/// re-render); the app awaits nothing on them.
pub trait AppObserver: Send + Sync {
    /// Signals that `surface`'s snapshot changed.
    fn surface_changed(&self, surface: Surface);

    /// Signals that `account`'s server has just refused its stored sign-in, once per refusal: the
    /// moment a host can ask a question the refusal raises, such as whether a Nextcloud server
    /// asked this device to wipe the account. Nothing by default.
    fn signin_refused(&self, _account: &engine_api::AccountId) {}
}

/// Host-resolved bytes for one composer blob handle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposerBlob {
    /// The opaque blob handle emitted by the composer output.
    pub handle: DraftBlobHandle,
    /// The attachment bytes for that handle.
    pub bytes: Vec<u8>,
}

impl ComposerBlob {
    /// Builds a resolved composer blob.
    #[must_use]
    pub fn new(handle: DraftBlobHandle, bytes: Vec<u8>) -> Self {
        Self { handle, bytes }
    }
}

/// One of a message's files, written to disk and ready for a composer to carry: what a
/// forward passes on, and what a resumed draft opens holding again.
///
/// Produced by [`crate::App::stage_message_attachments`]. A host puts these in its composer's
/// attachment list, where they are removable like any file the user picked, and hands them back
/// at submit as the file attachments they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedAttachment {
    /// Where the bytes are, on this device, now. Uniquified, so it is not what the recipient
    /// sees; a host shows [`Self::file_name`].
    pub path: String,
    /// The name the sender gave the file: what goes on the outgoing part and on screen.
    pub file_name: String,
    /// The media type the sender declared.
    pub media_type: String,
}

/// Suggested recipients for a reply or reply-all, for a host to pre-fill the composer's
/// editable `To`/`Cc` fields (which the user may then edit before sending). Each is a
/// comma-separated address list. A plain reply has an empty `cc`; both are empty when the
/// original message can't be resolved. Produced by [`crate::App::reply_recipients`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecipientSuggestion {
    /// The suggested `To` field: the original's `Reply-To`, else its `From`.
    pub to: String,
    /// The suggested `Cc` field: for a reply-all, the other original recipients; empty
    /// for a plain reply.
    pub cc: String,
}

/// What one action does to every row the user has selected.
///
/// One variant per button a selection bar offers. Read and unread are separate variants rather
/// than one carrying a flag, because the bar shows a single button whose label the client picks
/// from what is selected (`docs/list-selection.md`); the same for flag and unflag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkAction {
    /// Mark every selected message read.
    MarkRead,
    /// Mark every selected message unread.
    MarkUnread,
    /// Flag every selected message.
    Flag,
    /// Unflag every selected message.
    Unflag,
    /// Move every selected message to its account's Archive folder.
    Archive,
    /// Move every selected message to its account's Trash folder (recoverable).
    Delete,
    /// **Permanently** delete every selected message (irreversible: not a Trash move).
    PermanentlyDelete,
}

/// Which folders an active search covers.
///
/// Search answers "where is that message", so it looks **everywhere** by default; every
/// account, every folder, and offers narrowing as a filter, the way Outlook does. The one
/// folder left out of the default is Trash: a message the user threw away is not what they
/// are looking for, and a deleted copy sitting beside the live one is noise. Trash is still
/// reachable; open it and search [`CurrentFolder`](Self::CurrentFolder).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchScope {
    /// Every account, every folder, except each account's Trash. The default.
    #[default]
    AllFolders,
    /// Only what the mailbox list was showing when the search started: the selected folder,
    /// or (in the unified view) every account's Inbox. Mirrors the list exactly, so
    /// searching *inside* Trash (or an account's all-mail view) finds trashed mail.
    CurrentFolder,
}
