//! Settings → Labels as the core decides it (`docs/labels.md`): the accounts, the selected
//! account's labels with every control on them, and what the last change came to. A client draws
//! this and words every state and refusal from the catalog; it keeps no rule of its own about any
//! of it.

use crate::{ControlState, LabelLook, Swatch};

/// Whether an account offers labels, as far as the core knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelsOffer {
    /// It keeps labels this app can change.
    Offered,
    /// It keeps none this app can reach.
    NotOffered,
    /// Its mailbox is not connected.
    NotConnected,
    /// Not asked yet: the page asks every account when it opens.
    NotKnownYet,
}

/// An account in the page's picker, in the account order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LabelsAccount {
    /// What `LabelsIntent::SelectAccount` names it by.
    pub account_id: String,
    /// Its address: the label a person reads.
    pub email: String,
    pub offer: LabelsOffer,
}

/// What the page shows for the selected account, in place of its labels where they are not listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelsListState {
    /// No account is used for mail: the page says so, with nothing to pick.
    NoAccounts,
    /// Being read, or the account not connected yet: the platform's spinner.
    Loading,
    /// Its mailbox is not connected.
    NotConnected,
    /// It offers no labels: the page says so, and offers nothing.
    NotOffered,
    /// The local store could not be read; `refresh` tries again.
    Failed,
    /// Listed: the rows are its labels, and none means it has none.
    Listed,
}

/// Where an account keeps its labels' names and colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelsKept {
    /// With the account.
    Account,
    /// On this device only: the page says so (`labels_kept_on_device`).
    Device,
}

/// What a delete adds to the question that confirms it. Every delete says the label comes off every
/// message and the mail stays (`labels_delete_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelDeleteNote {
    /// Nothing more.
    Plain,
    /// The labels inside it stay, under their own names (`labels_delete_sublabels_stay`).
    SublabelsStay,
    /// It comes off events and contacts that carry it too (`labels_delete_events_contacts`).
    EventsAndContacts,
    /// The name and colour this device keeps for it are forgotten (`labels_delete_device`).
    ForgetsDeviceName,
}

/// One label on the page.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LabelRow {
    /// The label as it looks, whole name included (on Gmail it holds the names above it,
    /// `Parent/Child`); its `id` is what an intent names the label by.
    pub look: LabelLook,
    /// A change to it has not reached the account yet: drawn as the platform's spinner on the row.
    pub waiting: bool,
    /// Present where the account offers Rename.
    pub rename: Option<ControlState>,
    /// Present where the account offers Colour.
    pub recolour: Option<ControlState>,
    /// Present where the account offers Delete.
    pub delete: Option<ControlState>,
}

/// One colour the picker offers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LabelPaletteColour {
    /// What `LabelsIntent` names it by, `#rrggbb`.
    pub colour: String,
    pub light: Swatch,
    pub dark: Swatch,
}

/// Which change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelChangeKind {
    Create,
    Rename,
    Recolour,
    Delete,
}

/// Why a name cannot be given to a label. The client words it (`labels_name_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelNameProblem {
    /// Empty, or only space.
    Blank,
    /// Space at either end.
    Padded,
    /// Longer than the account takes, in characters.
    TooLong { max: u32 },
    /// Another label has it, ignoring case.
    Taken,
    /// Only the case differs from the label's own name, which Microsoft treats as the same.
    CaseOnly,
    /// A name the app uses itself.
    Reserved,
    /// The account cannot keep a label of this name.
    Unusable,
}

/// The answer to `label_name_check`: enable Save only on `Valid`, and word `Refused`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelNameCheck {
    Valid,
    Refused { problem: LabelNameProblem },
}

/// Why a change could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelsFailure {
    /// The account did not answer.
    Unreachable,
    /// The account refused the sign-in.
    SignIn,
    /// The account refused this sign-in the change.
    NotPermitted,
    /// Anything else.
    Failed,
}

/// What a change came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelsResult {
    /// Made.
    Done,
    /// Waiting for the account, which did not answer; it is made when it does.
    Queued,
    /// The name is not one a label may have; nothing was sent.
    Refused {
        problem: LabelNameProblem,
    },
    /// Another label has the name, found out by the account.
    NameTaken,
    /// The label is gone or was changed elsewhere meanwhile.
    ChangedElsewhere,
    /// The account may have made it, and did not say so; the list has been read again.
    MayHaveSaved,
    Failed {
        failure: LabelsFailure,
    },
    /// The account went before the change was made.
    AccountGone,
}

/// The last change and what it came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct LabelsOutcome {
    /// Grows with each change: act on each outcome once.
    pub serial: u64,
    pub change: LabelChangeKind,
    pub result: LabelsResult,
    /// A confirmation that needs no reading: a toast rather than a line on the page.
    pub transient: bool,
    /// Whether it answers New label… in the label picker rather than the page: a picker that
    /// waits on its own outcome takes the first newer one with this set, and no other.
    pub from_picker: bool,
}

/// What runs on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LabelsWork {
    /// The accounts are asked, or the selected account's labels read.
    Reading,
    /// A change is being written.
    Writing { change: LabelChangeKind },
}

/// Settings → Labels.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LabelsPage {
    pub accounts: Vec<LabelsAccount>,
    /// The account shown: `None` only while no account is used for mail.
    pub selected: Option<String>,
    /// The account picker: held while a change is written or waits.
    pub picker: ControlState,
    /// Reads the selected account's labels again, and is Try again after a failed read: held
    /// while work runs, running while a read runs.
    pub refresh: ControlState,
    pub state: LabelsListState,
    /// The selected account's labels, sorted by name.
    pub labels: Vec<LabelRow>,
    /// Names of labels asked for and not made yet, as rows that wait.
    pub creating: Vec<String>,
    /// New label; absent where the account offers no labels.
    pub add: Option<ControlState>,
    /// The colours a change may use; none where the account offers none.
    pub colours: Vec<LabelPaletteColour>,
    /// The longest name the account takes, in characters.
    pub max_name_len: Option<u32>,
    pub kept: LabelsKept,
    pub delete_note: LabelDeleteNote,
    pub work: Option<LabelsWork>,
    pub outcome: Option<LabelsOutcome>,
}
