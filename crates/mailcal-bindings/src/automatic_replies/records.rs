//! Settings → Automatic replies as the core decides it (`docs/automatic-replies.md`): the accounts,
//! the selected account's reply with every control on its form, and what the last change came
//! to. A client draws this, formats the days and times, and words every kind from the catalog; it
//! keeps no rule of its own about any of it.

use crate::ControlState;

/// Whether an account offers an automatic reply, as far as the core knows. A client draws it
/// beside the account in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticRepliesOffer {
    /// Its server keeps a reply this app can read.
    Offered,
    /// It keeps none this app can reach: a Microsoft account, a server without ManageSieve.
    NotOffered,
    /// Its mailbox is not connected.
    NotConnected,
    /// Not asked yet.
    NotKnownYet,
}

/// An account in the page's picker, in the account order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticRepliesAccount {
    /// What `AutomaticRepliesIntent::SelectAccount` names it by.
    pub account_id: String,
    /// Its address: the label a person reads.
    pub email: String,
    pub offer: AutomaticRepliesOffer,
}

/// Why the reply could not be read or written. The client words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticRepliesFailure {
    /// The server did not answer; Try again may help.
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

/// What the page shows for the selected account, in place of the form where its reply is not
/// read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticRepliesState {
    /// No account is used for mail.
    NoAccounts,
    /// Being read for the first time, or the account not connected yet: the platform's spinner.
    Loading,
    /// Its mailbox is not connected.
    NotConnected,
    /// It offers no automatic reply: the page says so, and offers nothing.
    NotOffered,
    /// The read failed, for this reason; the page's `refresh` tries again.
    Failed { failure: AutomaticRepliesFailure },
    /// Read: `form` is its reply.
    Read,
}

/// Who gets the reply. The client words each from the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyAudience {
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

/// Which window the account's reply can run in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyWindow {
    /// A start, an end, both or neither.
    EitherEnd,
    /// Both ends or neither.
    BothEnds,
}

/// One end of the reply's window, which `AutomaticReplyChange::SetDate` and `SetTime` name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyBound {
    /// "Start": the moment the reply starts being sent.
    Start,
    /// "End": the moment it stops.
    End,
}

/// One end of the reply's window: a day picker that may be left empty, and a time picker beside
/// it, drawn while there is a day.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticReplyMoment {
    /// The day, `YYYY-MM-DD` on the display zone's calendar; `None` for none: no start runs the
    /// reply from the moment it is on, no end runs it on until it is switched off.
    pub date: Option<String>,
    /// `HH:MM` on the display zone's 24-hour clock, present with `date`; `00:00` until a time is
    /// set. A client formats it as the person's 12 or 24-hour clock.
    pub time: Option<String>,
    pub control: ControlState,
}

/// What the message's editor opens with.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyBody {
    /// Sanitised HTML, for the editor's `setSignatureBody`.
    Html { html: String },
    /// Text, for a reply read without HTML: the editor's `setPlainText`, after an empty
    /// `setSignatureBody`.
    Text { text: String },
}

/// The message, written in the shared composer bundle hosted as the signature editor hosts it
/// (`docs/automatic-replies.md` rule 8).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticReplyMessage {
    /// What the editor opens with.
    pub body: AutomaticReplyBody,
    /// The message as text, for a row that shows it without an editor (Android's preview row):
    /// the text of `body`, following every `SetMessage`. A client never reads the HTML itself.
    pub preview: String,
    /// Changes when the core puts another message in the form than the editor sent (another
    /// account, Discard, the reply read again): an editor that loaded an older seed loads `body`.
    pub seed: u64,
    pub control: ControlState,
}

/// A text field.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticReplyText {
    pub text: String,
    pub control: ControlState,
}

/// The audience picker, drawn only where it offers more than one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticReplyAudiencePicker {
    pub selected: AutomaticReplyAudience,
    /// In this order, `Everyone` first.
    pub offered: Vec<AutomaticReplyAudience>,
    pub control: ControlState,
}

/// Why Save is held. The client says it above Save.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyRefusal {
    /// The reply says nothing: every transport keeps one with a body, on or off.
    NoMessage,
    /// The end is not after the start.
    EndNotAfterStart,
    /// The account keeps a start only with an end, and an end only with a start.
    NeedsBothEnds,
    /// The account cannot keep the reply as it stands: a part set elsewhere it does not hold.
    NotHeld,
}

/// The selected account's reply as the form holds it. Each field is `None` where the account
/// cannot hold it, so the client draws nothing there.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticReplyForm {
    /// The switch: whether the reply is sent.
    pub enabled: bool,
    pub switch: ControlState,
    /// The reply as the server holds it is being sent now: on, and inside its window.
    pub sending_now: bool,
    /// Which window the account holds; `None` where it holds none, and `start` and `end` are
    /// `None` too.
    pub window: Option<AutomaticReplyWindow>,
    /// "Start".
    pub start: Option<AutomaticReplyMoment>,
    /// "End", optional.
    pub end: Option<AutomaticReplyMoment>,
    /// The subject, where the account keeps one; empty lets the server choose.
    pub subject: Option<AutomaticReplyText>,
    pub message: AutomaticReplyMessage,
    /// Who gets it, where the account offers a choice.
    pub audience: Option<AutomaticReplyAudiencePicker>,
    /// Why Save is held, where it is: said only once the form was changed.
    pub refusal: Option<AutomaticReplyRefusal>,
    /// Writes the form; enabled once something changed and nothing is refused, running while
    /// it is written.
    pub save: ControlState,
    /// Puts the form back to the reply as read; offered once something changed.
    pub discard: Option<ControlState>,
}

/// Which change to the reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticRepliesChangeKind {
    /// The form's Save.
    Save,
    /// Turn off, from the notice.
    TurnOff,
}

/// What writing the reply did to the account's own mail rules, where it did something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyRulesEffect {
    /// The server switched the account's own rules off when the reply went on: they stop until
    /// switched on again with the provider.
    SwitchedOff,
    /// The reply is off, and the account's own rules, switched off earlier, still do not run.
    StillOff,
    /// The server cannot say whether the account's own rules still run.
    Unknown,
}

/// What a change came to. The client words it on the page.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyResult {
    /// Written and read again; `rules` says what it did to the account's own rules, where it did
    /// something.
    Saved {
        rules: Option<AutomaticReplyRulesEffect>,
    },
    /// The reply changed elsewhere since it was read, so nothing was written. It was read again;
    /// the form keeps what was typed, and the next Save replaces the reply.
    ChangedElsewhere,
    /// The request went out and no answer came, so it may have been written. The reply was read
    /// again.
    MayHaveSaved,
    /// Not written, for this reason; the form keeps what was typed.
    Refused { failure: AutomaticRepliesFailure },
    /// Not written: the account was removed or is no longer used for mail.
    AccountGone,
}

/// The last change and what it came to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticRepliesOutcome {
    /// Grows with each change: a client says each outcome once.
    pub serial: u64,
    /// The account whose reply it was. The page carries an outcome only while that account is
    /// shown, or once it is gone.
    pub account_id: String,
    pub change: AutomaticRepliesChangeKind,
    pub result: AutomaticReplyResult,
    /// A confirmation that needs no reading (written, the account's rules untouched): a toast or
    /// snackbar that takes no layout space. Every other outcome stays in its place.
    pub transient: bool,
}

/// The one thing a client offers beside a failed read, where something other than Try again can
/// help.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticRepliesRemedy {
    /// The account signs in through its provider and the grant lacks the permission its reply
    /// needs: sign it in again as its page does (`AccountPageIntent::SignIn`).
    SignInAgain,
}

/// Settings → Automatic replies (pulled after `Surface::AutomaticReplies` and
/// `Surface::Settings`). Read from memory, so a UI thread may ask it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticRepliesPage {
    /// Every account used for mail, in the account order: the picker.
    pub accounts: Vec<AutomaticRepliesAccount>,
    /// The account shown: `None` only while no account is used for mail. Until the person
    /// chooses one it is the first that offers a reply.
    pub selected: Option<String>,
    /// The picker: held while a change is written or the form holds one not saved.
    pub picker: ControlState,
    pub state: AutomaticRepliesState,
    /// The selected account's reply, while `state` is `Read`: as last read where a later read
    /// failed, with what was typed on it.
    pub form: Option<AutomaticReplyForm>,
    /// Why the last read failed, where a reply was read before: `state` stays `Read` and the form
    /// stays as it is. The client says it above the form (`automatic_replies_read_again_failed`
    /// with the failure's words), and `refresh` tries again; it goes once a read succeeds.
    pub read_failed: Option<AutomaticRepliesFailure>,
    /// Reads the reply again, and is Try again after a failed read: running while a read runs.
    pub refresh: ControlState,
    /// Offered beside a failed read (`state` `Failed`, or `read_failed`) where Try again cannot
    /// help.
    pub remedy: Option<AutomaticRepliesRemedy>,
    /// What the last change came to, until the next one's is known.
    pub outcome: Option<AutomaticRepliesOutcome>,
}
