//! Settings → Automatic replies as the core holds it (`docs/automatic-replies.md`): every account
//! used for mail and whether it offers an automatic reply, the selected account's reply as its
//! server answered it with the form that changes it, and what the last change came to.
//!
//! Dates are `YYYY-MM-DD` and times `HH:MM`, on the person's display zone's wall clock; a client
//! formats them and words every kind from the catalog. A reply's subject and text are mail
//! content.

/// Whether an account offers an automatic reply, as far as the core knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyOffer {
    /// Its server keeps a reply this app can read.
    Offered,
    /// It keeps none this app can reach.
    NotOffered,
    /// Its mailbox is not connected, so it cannot be asked.
    NotConnected,
    /// It has not been asked yet.
    NotKnownYet,
}

/// An account on the page's picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyAccountRow {
    /// The account's id, which the selection names it by.
    pub account_id: String,
    /// Its address, its label.
    pub email: String,
    /// Whether it offers a reply.
    pub offer: ReplyOffer,
}

/// Why the reply could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyFailure {
    /// The server did not answer; trying again may help.
    Unreachable,
    /// The server refused the account's sign-in.
    SignIn,
    /// The server refused this account its reply: a permission the sign-in lacks.
    NotPermitted,
    /// The account has no room for the reply.
    StorageFull,
    /// The server refused the reply as written.
    NotAccepted,
    /// Anything else.
    Failed,
}

/// What the page shows for the selected account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyListState {
    /// No account is used for mail.
    NoAccounts,
    /// Being read for the first time, or the account not connected yet.
    Loading,
    /// Its mailbox is not connected.
    NotConnected,
    /// It offers no reply.
    NotOffered,
    /// The read failed.
    Failed(ReplyFailure),
    /// Read: the form shows its reply.
    Read,
}

/// Who gets a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ReplyAudienceView {
    /// Every sender.
    Everyone,
    /// Only senders in the account's contacts.
    Contacts,
    /// Only senders inside the account's organisation.
    Organization,
    /// Senders inside the organisation, and outside senders in the account's contacts.
    OrganizationAndContacts,
    /// Only senders both inside the organisation and in the account's contacts.
    ContactsInOrganization,
}

/// Which window an account's reply can run in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyWindow {
    /// A start, an end, both or neither.
    EitherEnd,
    /// Both ends or neither.
    BothEnds,
}

/// One end of the reply's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyBound {
    /// The moment the reply starts being sent.
    Start,
    /// The moment it stops.
    End,
}

/// One end of the reply's window, as the form shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyMomentView {
    /// The day, `YYYY-MM-DD`; `None` for no moment at that end.
    pub date: Option<String>,
    /// The time on that day, `HH:MM`; present with a day, and `00:00` until one is set.
    pub time: Option<String>,
}

/// What the reply's editor opens with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyBody {
    /// HTML, sanitised: the reply's own, or what was typed.
    Html(String),
    /// Text, for a reply read without HTML.
    Text(String),
}

/// The reply's message, as the form holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyMessageView {
    /// What the editor opens with.
    pub body: ReplyBody,
    /// The message as text, for a row that shows it without an editor: the text of `body`.
    pub preview: String,
    /// Changes when the core puts another message in the form than the editor sent it (another
    /// account, Discard, the reply read again): an editor showing an older seed loads `body`.
    pub seed: u64,
}

/// Why Save is held on the form's reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyRefusal {
    /// The reply says nothing: every transport keeps one with a body, on or off.
    NoMessage,
    /// The end is not after the start, so the reply would never be sent.
    EndNotAfterStart,
    /// The account keeps a start only with an end, and an end only with a start.
    NeedsBothEnds,
    /// The account cannot keep the reply as it stands: a part read from elsewhere it does not
    /// hold.
    NotHeld,
}

/// The selected account's reply, as the form shows it and as far as it has been changed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts the form draws, each on its own"
)]
pub struct ReplyFormView {
    /// Whether the reply is switched on.
    pub enabled: bool,
    /// Whether the reply as the server holds it is being sent now: on, and inside its window.
    pub sending_now: bool,
    /// Which window the account holds; `None` where it holds none, so no moment is offered.
    pub window: Option<ReplyWindow>,
    /// When the reply starts being sent.
    pub start: ReplyMomentView,
    /// When it stops.
    pub end: ReplyMomentView,
    /// The subject, where the account keeps one; empty lets the server choose.
    pub subject: Option<String>,
    /// The message sent.
    pub message: ReplyMessageView,
    /// Who gets the reply.
    pub audience: ReplyAudienceView,
    /// The audiences the account offers, in this order; one means there is nothing to choose.
    pub audiences: Vec<ReplyAudienceView>,
    /// Whether anything was changed since the reply was read.
    pub changed: bool,
    /// Why Save is held, where it is.
    pub refusal: Option<ReplyRefusal>,
    /// Whether Save may be pressed: something changed, nothing refused, nothing being written.
    pub can_save: bool,
}

/// Which change to the reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyChangeKind {
    /// The form's Save.
    Save,
    /// Turn off, from the notice.
    TurnOff,
}

/// What writing the reply did to the account's own mail rules, where it did something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyRulesEffect {
    /// The server switched the account's own rules off when the reply went on.
    SwitchedOff,
    /// The reply is off, and the account's own rules, switched off earlier, still do not run.
    StillOff,
    /// The server cannot say whether the account's own rules still run.
    Unknown,
}

/// What a change came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyResult {
    /// Written and read again; `rules` says what it did to the account's own rules, where it
    /// did something.
    Saved {
        /// What it did to the account's rules.
        rules: Option<ReplyRulesEffect>,
    },
    /// The reply changed elsewhere since it was read, so nothing was written; it was read again,
    /// and the next Save replaces it.
    ChangedElsewhere,
    /// The request went out and no answer came: it may have been written. It was read again.
    MayHaveSaved,
    /// Not written, for this reason.
    Refused {
        /// Why.
        failure: ReplyFailure,
    },
    /// Not written: the account was removed, or is no longer used for mail.
    AccountGone,
}

/// The last change and what it came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyOutcome {
    /// Grows with each change, so a client acts on each outcome once.
    pub serial: u64,
    /// The account whose reply it was: the page says it only while that account is shown, or
    /// once it is gone.
    pub account_id: String,
    /// Which change.
    pub change: ReplyChangeKind,
    /// What it came to.
    pub result: ReplyResult,
    /// Whether it is a confirmation that needs no reading (written, the rules untouched).
    pub transient: bool,
}

impl ReplyOutcome {
    /// Whether `result` is a confirmation, shown briefly, rather than something to read.
    #[must_use]
    pub fn is_transient(result: &ReplyResult) -> bool {
        matches!(result, ReplyResult::Saved { rules: None })
    }
}

/// What runs on the page: one piece of work at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyWork {
    /// The selected account's reply is being read.
    Reading,
    /// A change is being written.
    Writing(ReplyChangeKind),
}

/// Settings → Automatic replies, as the core holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticRepliesView {
    /// Every account used for mail, in the account order.
    pub accounts: Vec<ReplyAccountRow>,
    /// The account shown: `None` only while no account is used for mail.
    pub selected: Option<String>,
    /// What is shown for it.
    pub state: ReplyListState,
    /// Its reply, while it is read: as last read where a later read failed.
    pub form: Option<ReplyFormView>,
    /// Why the last read of a reply read before failed; the form stays on the reply as last read.
    pub read_failed: Option<ReplyFailure>,
    /// What runs on the selected account.
    pub work: Option<ReplyWork>,
    /// Whether the form's fields are held: a change is written or waits.
    pub fields_held: bool,
    /// Whether Save, Discard and Refresh are held: a change is written or waits, or the shown
    /// account's reply is read or waits to be.
    pub held: bool,
    /// Whether the account picker is held: a change is written or waits, or the form holds a
    /// change not saved.
    pub picker_held: bool,
    /// What the last change came to, until the next one's is known.
    pub outcome: Option<ReplyOutcome>,
}

/// An account whose automatic reply is being sent now, for the notice that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplySending {
    /// The account's id.
    pub account_id: String,
    /// Names the reply as it stands: another window, other words or another audience is another
    /// reply, which a dismissal of this one does not hide.
    pub fingerprint: String,
    /// Whether its Turn off is being written or waits to be.
    pub turning_off: bool,
    /// Whether the last Turn off on this reply left it being sent: the notice says the remedy
    /// failed until the reply changes or Turn off is asked again.
    pub turn_off_failed: bool,
}
