//! Settings → Labels as the core holds it (`docs/labels.md`): every account used for mail and
//! whether it offers labels, the selected account's labels with what may be done to each, and what
//! the last change came to.
//!
//! No sentence is built here: the core has no locale, and a client words each state, refusal and
//! outcome from the catalog. A label's name is the person's data.

pub use crate::label_name::{LabelNameProblem, LabelNameQuery, check_label_name};
use crate::labels::{LabelLook, LabelPaletteEntry};

/// Whether an account offers labels, as far as the core knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelsOffer {
    /// It keeps labels this app can change.
    Offered,
    /// It keeps none this app can reach (a Gmail account whose connection cannot be made now).
    NotOffered,
    /// Its mailbox is not connected, so it cannot be asked.
    NotConnected,
    /// It has not been asked yet: the page has not opened since the account connected.
    NotKnownYet,
}

/// An account on the page's picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelsAccountRow {
    /// The account's id, which the selection names it by.
    pub account_id: String,
    /// Its address, its label.
    pub email: String,
    /// Whether it offers labels.
    pub offer: LabelsOffer,
}

/// What the page shows for the selected account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelsListState {
    /// No account is used for mail, so there is nothing to show labels of.
    NoAccounts,
    /// Being read for the first time, or the account not connected yet.
    Loading,
    /// Its mailbox is not connected.
    NotConnected,
    /// It offers no labels.
    NotOffered,
    /// The store could not be read.
    Failed,
    /// Listed: the rows are its labels, none when it has none.
    Listed,
}

/// Where an account keeps its labels' names and colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelsKept {
    /// With the account: another mail app shows them too.
    Account,
    /// On this device only (IMAP and JMAP): the account holds a keyword and nothing else.
    Device,
}

/// What a delete adds to the question that confirms it, beyond what every delete says: the label
/// comes off every message, and the mail stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelDeleteNote {
    /// Nothing more.
    Plain,
    /// The labels inside this one stay, under their own names (Gmail).
    SublabelsStay,
    /// It comes off events and contacts that carry it too (Microsoft).
    EventsAndContacts,
    /// The name and colour this device keeps for it are forgotten.
    ForgetsDeviceName,
}

/// One label on the page and what may be done to it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one control of a row each, offered on its own"
)]
pub struct LabelRowView {
    /// How it looks; its `id` names the label in an intent.
    pub look: LabelLook,
    /// Whether a change to it has not reached the account yet: written now, or queued in the
    /// outbox. The account reports no progress, so this is the whole of "in progress". A second
    /// change to it waits for the first: the core refuses it, and a client holds the row's
    /// controls meanwhile.
    pub waiting: bool,
    /// Whether the account offers Rename.
    pub can_rename: bool,
    /// Whether the account offers Colour: it has colours to choose from, or this device keeps
    /// them.
    pub can_recolour: bool,
    /// Whether the account offers Delete.
    pub can_delete: bool,
}

/// What a change is to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelChangeKind {
    /// A new label.
    Create,
    /// A new name.
    Rename,
    /// A new colour, or none.
    Recolour,
    /// Removing the label.
    Delete,
}

/// Why a change could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelsFailure {
    /// The account did not answer; the change is queued and is tried again.
    Unreachable,
    /// The account refused the sign-in.
    SignIn,
    /// The account refused this sign-in the change: a permission it lacks.
    NotPermitted,
    /// Anything else.
    Failed,
}

/// What a change came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelsResult {
    /// Made.
    Done,
    /// Waiting for the account, which did not answer: it is made when it does.
    Queued,
    /// The name is not one a label may have; nothing was sent. The page's check says the same
    /// before Save.
    Refused(LabelNameProblem),
    /// Another label has the name, found out by the account.
    NameTaken,
    /// The label is gone or was changed elsewhere meanwhile.
    ChangedElsewhere,
    /// The account may have made it, and did not say so. It is not repeated: the list, read
    /// again, says which.
    MayHaveSaved,
    /// The account's answer, other than the above.
    Failed(LabelsFailure),
    /// The account was removed, or is no longer used for mail, before the change was made.
    AccountGone,
}

/// The last change and what it came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelsOutcome {
    /// Grows with each change, so a client acts on each outcome once.
    pub serial: u64,
    /// Which change.
    pub change: LabelChangeKind,
    /// What it came to.
    pub result: LabelsResult,
    /// Whether it is a confirmation that needs no reading, which a client shows as a toast that
    /// takes no room; otherwise it stays on the page.
    pub transient: bool,
    /// Whether it answers New label… in the label picker rather than the page, so a picker
    /// waiting on its own outcome takes no other.
    pub from_picker: bool,
}

/// What runs on the page: one piece of work at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelsWork {
    /// The accounts are being asked whether they offer labels, or the selected account's read.
    Reading,
    /// A change is being written.
    Writing(LabelChangeKind),
}

/// Settings → Labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelsView {
    /// Every account used for mail, in the account order.
    pub accounts: Vec<LabelsAccountRow>,
    /// The account shown, which the picker names: `None` only while no account is used for mail.
    pub selected: Option<String>,
    /// What is shown for it.
    pub state: LabelsListState,
    /// Its labels, sorted by name.
    pub labels: Vec<LabelRowView>,
    /// The names of labels asked for and not made yet, in the order asked.
    pub creating: Vec<String>,
    /// Whether New label is offered.
    pub can_add: bool,
    /// The colours a change may use on this account; none where it offers none.
    pub colours: Vec<LabelPaletteEntry>,
    /// The longest name the account takes, in characters, where it has a limit.
    pub max_name_len: Option<usize>,
    /// Where the account keeps names and colours.
    pub kept: LabelsKept,
    /// What a delete adds to its question.
    pub delete_note: LabelDeleteNote,
    /// What runs.
    pub work: Option<LabelsWork>,
    /// Whether the rows and New are held: a change is written or waits, or the shown account's
    /// labels are read. The core refuses what they would send meanwhile.
    pub held: bool,
    /// Whether the account picker is held: a change is written or waits.
    pub picker_held: bool,
    /// What the last change came to, until the next one's is known.
    pub outcome: Option<LabelsOutcome>,
}

impl LabelsOutcome {
    /// Whether `result` is a confirmation, shown briefly, rather than something to read.
    #[must_use]
    pub fn is_transient(result: LabelsResult) -> bool {
        matches!(result, LabelsResult::Done)
    }
}
