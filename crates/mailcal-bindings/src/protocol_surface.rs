//! The *out* half of the unidirectional loop: the [`Surface`]s a host observes and the
//! [`Observer`] callback the app signals them through.
//!
//! Beside `protocol.rs` rather than in it, which holds the *in* half (the intents). The two
//! are read at different moments (a client wires the observer once and dispatches intents
//! forever), and together they crossed the 500-line limit.

/// A surface a host observes and pulls a snapshot for.
#[derive(uniffi::Enum)]
pub enum Surface {
    /// The mailbox/message list.
    MailboxList,
    /// The calendar agenda.
    Calendar,
    /// The settings surface: the active display timezone and any pending change.
    Settings,
    /// What the person's other devices have to say (pulled via `MailcalApp::allodia_devices`):
    /// a pass starting or ending. Nothing else moves with it, so a host redraws only the
    /// Accounts card and the first-run card, which also follow `AccountPage` for each Keep.
    OtherDevices,
    /// An account's page and what runs on it: a change starting, waiting or ending, an answer the
    /// page asked a server for, a browser sign-in moving (pulled via `MailcalApp::account_page`,
    /// `MailcalApp::browser_sign_in`, `MailcalApp::accounts_notice` and the questions the page
    /// shares with other screens). A change that stores something read elsewhere raises
    /// `Settings` besides, so a host redraws only what draws an account's page or its work.
    AccountPage,
    /// The signature library and each account's two signatures (pulled via
    /// `MailcalApp::signatures_page`): a signature saved or deleted, a change to them starting or
    /// ending, and an account's assignment changing. A host redraws Settings → Signatures and the
    /// composer's signature picker.
    Signatures,
    /// Settings → Writing style and the learning flow (`docs/ai.md`): the library or a slot
    /// changing, learning starting, moving or ending, and whether the assistant is offered.
    WritingStyle,
    /// Settings → Rules and its editor (pulled via `MailcalApp::rules_page` and
    /// `MailcalApp::rule_editor`; `docs/mail-rules.md`): an account asked whether it offers
    /// rules, its rules read, the editor opening, changing or closing, and a change starting or
    /// ending. A host redraws Settings → Rules and the open editor, and nothing else.
    Rules,
    /// Settings → Labels (pulled via `MailcalApp::labels_page`; `docs/labels.md`): an account
    /// asked whether it offers labels, its labels read, and a change starting, waiting or
    /// ending. A host redraws Settings → Labels, and nothing else.
    Labels,
    /// Settings → Automatic replies (pulled via `MailcalApp::automatic_replies_page`;
    /// `docs/automatic-replies.md`): an account's reply read, the form changing, a change
    /// starting or ending, and a reply starting or stopping being sent. A host redraws Settings →
    /// Automatic replies, and nothing else.
    AutomaticReplies,
    /// The scheduling assistant beside an open event editor (pulled via
    /// `MailcalApp::scheduling_snapshot` and `MailcalApp::scheduling_rooms`): an ask starting, an
    /// answer arriving, the editor's time or people changing, and the session opening or closing.
    /// A host redraws the assistant, and nothing else.
    Scheduling,
    /// Draft a reply in each composer (`docs/ai.md`): a draft starting, arriving, failing or
    /// stopping, and whether the assistant is offered.
    ReplyDraft,
    /// The own AI endpoint's form (pulled via `MailcalApp::ai_endpoint_form`): a save or a removal
    /// starting or ending, and whether the assistant is offered.
    AiEndpoint,
    /// The Allodia account's card (pulled via `MailcalApp::allodia_card`): its sign-in or
    /// sign-out moving, or the service refusing the stored sign-in. A host redraws Settings →
    /// Allodia account and the first-run card, and nothing else.
    Allodia,
    /// The reading view: the open message's fetched, sanitised body.
    Reading,
    /// The outgoing-send status; drives the composer's "sending…" → "sent" hint.
    Sending,
    /// Background mail-download progress; drives a "downloading Y of X" bar (pulled via
    /// `MailcalApp::sync_progress`).
    SyncProgress,
    /// Calendar write status: the outcome of the most recent create/edit/delete (pulled via
    /// `MailcalApp::calendar_write_status`); drives a small in-calendar spinner and warning.
    CalendarStatus,
    /// The contacts list: the unified people snapshot (pulled via `MailcalApp::contact_list`).
    Contacts,
    /// Contact write status: the outcome of the most recent create or edit (pulled via
    /// `MailcalApp::contact_write_status`); drives the editor's "saving…" state and the
    /// message a refused or unconfirmed write earns.
    ContactsStatus,
    /// A queued send the user asked to edit, waiting to be opened in the host's composer
    /// (pulled via `MailcalApp::compose_request`). It does **not** auto-clear: the message has
    /// already left the Outbox, so this is the only copy of it, and the host clears it once its
    /// composer holds it.
    ComposeRequest,
    /// Draft save status: how the most recent save of the message being composed ended
    /// (pulled via `MailcalApp::draft_status`); drives the composer's quiet "saved" hint.
    DraftStatus,
    /// The notices (pulled via `MailcalApp::notices`; `docs/notices.md`). Signalled whenever
    /// what the app can reach changes, whenever the core raises or settles a question, and
    /// whenever a notice is raised, closed or marked otherwise.
    Notices,
}

/// A foreign (Kotlin/Swift) observer the app notifies when a surface changes; the
/// host then pulls the new snapshot. Must be cheap and non-blocking.
#[uniffi::export(callback_interface)]
pub trait Observer: Send + Sync {
    /// Signals that `surface`'s snapshot changed.
    fn surface_changed(&self, surface: Surface);
}
