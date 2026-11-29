//! Settings → Automatic replies as the core decides it (`docs/automatic-replies.md`): the accounts,
//! the selected account's reply with every control on its form, and what the last change came
//! to. A client draws this, formats the days and words every kind from the catalog; it keeps no
//! rule of its own about any of it.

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

/// Which days the account's reply can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyDates {
    /// A first day, a last day, both or neither.
    EitherDay,
    /// Both days or neither.
    BothDays,
}

/// One end of the reply's window, a day picker that may be left empty.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticReplyDay {
    /// The day, `YYYY-MM-DD` on the display zone's calendar; `None` for none: no first day runs
    /// the reply from the moment it is on, no last day runs it on until it is switched off.
    pub date: Option<String>,
    /// `HH:MM` on the display zone's clock where the reply was set elsewhere to start at that time
    /// on the first day, or end at it on the last, and the day has not been changed since. A
    /// client says it beside the day (`automatic_replies_from_time`,
    /// `automatic_replies_until_time`); a day changed here is a whole day.
    pub time: Option<String>,
    pub control: ControlState,
}

/// What the form says about a reply held with formatting, under the text field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyFormatting {
    /// Before any change: the reply has formatting this app shows as plain text, kept until the
    /// text is changed (`automatic_replies_formatting_kept`).
    KeptUntilEdited,
    /// After a change: the reply is sent as plain text (`automatic_replies_formatting_plain`).
    PlainText,
}

/// The reply's text field, with what becomes of a reply held with formatting.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AutomaticReplyMessage {
    /// The text sent; a reply held as formatting only shows as its text.
    pub text: String,
    pub control: ControlState,
    /// Where the reply has formatting, said beside the field before the person types.
    pub formatting: Option<AutomaticReplyFormatting>,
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
    /// The last day is before the first day.
    EndsBeforeStart,
    /// The account keeps a first day only with a last day, and a last day only with a first.
    NeedsBothDays,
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
    /// Which days the account holds; `None` where it holds none, and `first_day` and `last_day`
    /// are `None` too.
    pub dates: Option<AutomaticReplyDates>,
    /// "First day".
    pub first_day: Option<AutomaticReplyDay>,
    /// "Last day", optional.
    pub last_day: Option<AutomaticReplyDay>,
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
    /// The selected account's reply, while `state` is `Read`.
    pub form: Option<AutomaticReplyForm>,
    /// Reads the reply again, and is Try again after a failed read: running while a read runs.
    pub refresh: ControlState,
    /// Offered beside a failed read where Try again cannot help.
    pub remedy: Option<AutomaticRepliesRemedy>,
    /// What the last change came to, until the next one's is known.
    pub outcome: Option<AutomaticRepliesOutcome>,
}
