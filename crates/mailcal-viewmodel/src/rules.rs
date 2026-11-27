//! Settings → Rules as the core holds it (`docs/mail-rules.md`): every account used for mail and
//! whether it offers rules, the selected account's rules as the server answered them, the editor
//! while one is open, and what the last change came to.
//!
//! Every part of a rule is a kind with its values, never a sentence: the core has no locale, and
//! a client words each kind from the catalog. Rule values, names and addresses are mail content.

/// Whether an account offers mail rules, as far as the core knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesOffer {
    /// Its server keeps rules this app can read.
    Offered,
    /// It keeps none this app can reach (a server without ManageSieve, a shared mailbox).
    NotOffered,
    /// Its mailbox is not connected, so it cannot be asked.
    NotConnected,
    /// It has not been asked yet: the page has not opened since the account connected.
    NotKnownYet,
}

/// An account on the page's picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesAccountRow {
    /// The account's id, which the selection names it by.
    pub account_id: String,
    /// Its address, its label.
    pub email: String,
    /// Whether it offers rules.
    pub offer: RulesOffer,
}

/// Why the rules could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesFailure {
    /// The server did not answer; trying again may help.
    Unreachable,
    /// The server refused the account's sign-in.
    SignIn,
    /// The server refused this account the rules: a permission the sign-in lacks.
    NotPermitted,
    /// The account has no room for the rules.
    StorageFull,
    /// The server refused the rules as written: too large, or a part it will not hold.
    NotAccepted,
    /// Anything else.
    Failed,
}

/// What the page shows for the selected account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesListState {
    /// No account is used for mail, so there is nothing to show rules of.
    NoAccounts,
    /// Being read for the first time, or the account not connected yet.
    Loading,
    /// Its mailbox is not connected.
    NotConnected,
    /// It offers no rules.
    NotOffered,
    /// The read failed.
    Failed(RulesFailure),
    /// Listed: the rows are its rules, none when it has none.
    Listed,
}

/// Which mail a condition tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleConditionKind {
    /// The sender's address.
    From,
    /// An address in `To`.
    To,
    /// An address in `Cc`.
    Cc,
    /// An address in `To` or `Cc`.
    ToOrCc,
    /// The subject.
    Subject,
    /// The text body.
    Body,
    /// A header field named by the row's header name.
    Header,
    /// The account's own address is in `To` or `Cc`.
    SentToMe,
    /// The message has an attachment.
    HasAttachment,
    /// Larger than the row's value, in KB (1024 bytes).
    LargerThan,
    /// Smaller than the row's value, in KB.
    SmallerThan,
    /// The sender marked it important.
    ImportanceHigh,
    /// The sender marked it unimportant.
    ImportanceLow,
}

impl RuleConditionKind {
    /// Every kind, in the order a picker lists them.
    pub const ALL: [Self; 13] = [
        Self::From,
        Self::To,
        Self::Cc,
        Self::ToOrCc,
        Self::Subject,
        Self::Body,
        Self::Header,
        Self::SentToMe,
        Self::HasAttachment,
        Self::LargerThan,
        Self::SmallerThan,
        Self::ImportanceHigh,
        Self::ImportanceLow,
    ];

    /// Whether the kind compares text, so it has an operator and values.
    #[must_use]
    pub fn is_text(self) -> bool {
        matches!(
            self,
            Self::From
                | Self::To
                | Self::Cc
                | Self::ToOrCc
                | Self::Subject
                | Self::Body
                | Self::Header
        )
    }

    /// Whether the kind takes exactly one value: a size.
    #[must_use]
    pub fn is_size(self) -> bool {
        matches!(self, Self::LargerThan | Self::SmallerThan)
    }
}

/// How a text is compared with a condition's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleTextOperator {
    /// It contains one of the values.
    Contains,
    /// It is one of the values.
    Is,
}

/// What an action does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuleActionKind {
    /// Moves the message to the row's folder.
    MoveToFolder,
    /// Files a copy in the row's folder and leaves the message where it is.
    CopyToFolder,
    /// Moves the message to Trash.
    MoveToTrash,
    /// Marks it read.
    MarkRead,
    /// Flags it.
    Flag,
    /// Marks it important.
    MarkImportanceHigh,
    /// Marks it unimportant.
    MarkImportanceLow,
    /// Sends it on to the row's addresses and keeps it.
    Forward,
    /// Sends it on to the row's addresses and keeps no copy in the account.
    Redirect,
    /// Deletes it for good, not to Trash.
    Delete,
}

impl RuleActionKind {
    /// Every kind, in the order a picker lists them.
    pub const ALL: [Self; 10] = [
        Self::MoveToFolder,
        Self::CopyToFolder,
        Self::MoveToTrash,
        Self::MarkRead,
        Self::Flag,
        Self::MarkImportanceHigh,
        Self::MarkImportanceLow,
        Self::Forward,
        Self::Redirect,
        Self::Delete,
    ];

    /// Whether the kind names a folder.
    #[must_use]
    pub fn names_folder(self) -> bool {
        matches!(self, Self::MoveToFolder | Self::CopyToFolder)
    }

    /// Whether the kind sends mail on to addresses.
    #[must_use]
    pub fn sends_on(self) -> bool {
        matches!(self, Self::Forward | Self::Redirect)
    }
}

/// A folder a rule files into, as the account lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleFolder {
    /// The folder's key, as the folder pane names it.
    pub key: String,
    /// Its own name.
    pub name: String,
    /// Its role, which a client draws the role's own name and glyph for.
    pub role: Option<crate::FolderRole>,
    /// How deep it is filed, for an indent.
    pub depth: u32,
}

/// One condition of a rule as a list row summarises it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleConditionSummary {
    /// Its kind; `None` for a part this app cannot show, which the client words as such.
    pub kind: Option<RuleConditionKind>,
    /// How its text is compared, for a text kind.
    pub operator: Option<RuleTextOperator>,
    /// The header field's name, for [`RuleConditionKind::Header`].
    pub header: Option<String>,
    /// Its values, any of which matches: text, or for a size its KB.
    pub values: Vec<String>,
    /// Whether its one value is a size in KB: a size kind.
    pub in_kb: bool,
    /// For a size kind, its KB as a number.
    pub size_kb: Option<u64>,
}

/// One action of a rule as a list row summarises it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleActionSummary {
    /// Its kind; `None` for a part this app cannot show.
    pub kind: Option<RuleActionKind>,
    /// Whether it files into a folder, so `folder` or `folder_path` names it.
    pub takes_folder: bool,
    /// The folder it files into, where the account lists it.
    pub folder: Option<RuleFolder>,
    /// Where `folder` is `None` for a folder kind: the folder's path as the rule names it, where
    /// it names one by path.
    pub folder_path: Option<String>,
    /// Where `folder` is `None` for a folder kind: the role the rule files into by, where it names
    /// one that no single folder of the account holds (Gmail's archive). With `folder_path` also
    /// `None`, it reads as a folder the account no longer has.
    pub folder_role: Option<crate::FolderRole>,
    /// The addresses it sends mail on to.
    pub addresses: Vec<String>,
}

/// What a rule does, by part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleSummary {
    /// Whether any one condition suffices, rather than every one.
    pub match_any: bool,
    /// Its conditions; none: every message.
    pub conditions: Vec<RuleConditionSummary>,
    /// Its exceptions.
    pub exceptions: Vec<RuleConditionSummary>,
    /// Its actions, in order.
    pub actions: Vec<RuleActionSummary>,
    /// Whether no later rule runs on mail it matched.
    pub stop: bool,
}

/// One rule on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts about a rule and what its row offers, each drawn on its own"
)]
pub struct RuleRowView {
    /// Names the rule in an intent, for as long as this listing stands.
    pub id: String,
    /// The same across reads for as long as the rule says the same: for list identity and focus
    /// only, never for an intent.
    pub key: String,
    /// Its name, where the server keeps one and it has one.
    pub name: Option<String>,
    /// What it does; `None` for a rule kept only as the server's own text.
    pub summary: Option<RuleSummary>,
    /// Whether it runs.
    pub enabled: bool,
    /// Whether the server marks it in error.
    pub in_error: bool,
    /// Whether it was made elsewhere and the editor cannot show it whole.
    pub made_elsewhere: bool,
    /// Whether the server lets nothing change it.
    pub read_only: bool,
    /// Whether it may be opened in the editor.
    pub can_edit: bool,
    /// Whether it may be switched on or off.
    pub can_toggle: bool,
    /// Whether the account keeps rules in an order this app may change.
    pub can_reorder: bool,
    /// Whether it may be deleted.
    pub can_delete: bool,
    /// Whether it is the first rule, so it cannot move up.
    pub first: bool,
    /// Whether it is the last rule, so it cannot move down.
    pub last: bool,
}

/// A part of a rule, by position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulePartView {
    /// The whole rule.
    Rule,
    /// How its conditions combine.
    Mode,
    /// Its condition at this index.
    Condition(u32),
    /// Its exception at this index.
    Exception(u32),
    /// Its action at this index.
    Action(u32),
    /// Its stop.
    Stop,
    /// Whether it runs.
    Enabled,
    /// Its name.
    Name,
    /// Its place in the order.
    Order,
}

/// Why a part of a rule would not be, or was not, kept as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleLossReason {
    /// The account's rules cannot say it.
    NotExpressible,
    /// The account keeps it with a difference.
    Approximated,
    /// The folder it names is not on the account.
    MissingFolder,
    /// The account will not send mail on there.
    ForwardNotAllowed,
    /// Over one of the account's limits.
    LimitExceeded,
    /// The server marks the rule in error.
    InError,
    /// A rule kept only as another kind of server's text.
    OtherServer,
    /// The server was asked to store it and did not.
    NotWritten,
    /// Stored anew beside the rule it was read as, which could not be removed.
    LeftBeside,
}

/// One part lost, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleLoss {
    /// Which part.
    pub part: RulePartView,
    /// Why.
    pub reason: RuleLossReason,
}

/// How much of a rule the account kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKept {
    /// All of it.
    Whole,
    /// Without a part: it does less.
    Reduced,
    /// Stored switched off.
    Disabled,
    /// None of it.
    NotKept,
}

/// A rule a write did not keep whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleReceiptRow {
    /// Its position among the rules written, from 0.
    pub position: u32,
    /// Its name, where it has one.
    pub name: Option<String>,
    /// How much was kept.
    pub kept: RuleKept,
    /// What was lost.
    pub losses: Vec<RuleLoss>,
}

/// Which change to the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesChangeKind {
    /// The editor's Save.
    Save,
    /// Switching a rule on or off.
    Toggle,
    /// Moving a rule one place earlier.
    MoveUp,
    /// Moving a rule one place later.
    MoveDown,
    /// Deleting a rule.
    Delete,
}

/// What a change came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesResult {
    /// Written. `not_kept` lists each rule the account did not keep whole.
    Saved {
        /// The rules not kept whole.
        not_kept: Vec<RuleReceiptRow>,
    },
    /// The rules changed elsewhere since they were read, so nothing was written; they were read
    /// again. `edited` says what became of the rule being edited.
    ChangedElsewhere {
        /// What became of the edited rule.
        edited: RuleElsewhere,
    },
    /// The request went out and no answer came: it may have been written. The rules were read
    /// again.
    MayHaveSaved,
    /// Not written, for this reason.
    Refused {
        /// Why.
        failure: RulesFailure,
    },
}

/// What became of the rule being edited when the rules changed elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleElsewhere {
    /// It is there as it was read, or no rule was being edited: Save writes the edit.
    Untouched,
    /// It was changed elsewhere and found again: Save replaces it with the version being edited.
    Changed,
    /// It was removed elsewhere: Save adds it as a new rule.
    Removed,
}

/// The last change and what it came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesOutcome {
    /// Grows with each change, so a client acts on each outcome once.
    pub serial: u64,
    /// Which change.
    pub change: RulesChangeKind,
    /// What it came to.
    pub result: RulesResult,
}

/// What runs on the page: one piece of work at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesWork {
    /// The accounts are being asked whether they offer rules, or the selected account's rules
    /// read.
    Reading,
    /// A change is being written; `rule` names the row it started from, `None` for a save.
    Writing {
        /// Which change.
        change: RulesChangeKind,
        /// The row it started from.
        rule: Option<String>,
    },
}

/// Settings → Rules, as the core holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts the page draws, each on its own"
)]
pub struct RulesView {
    /// Every account used for mail, in the account order.
    pub accounts: Vec<RulesAccountRow>,
    /// The account shown.
    pub selected: Option<String>,
    /// What is shown for it.
    pub state: RulesListState,
    /// Its rules, in the order the server applies them.
    pub rules: Vec<RuleRowView>,
    /// Whether its rules are stored and do not run.
    pub inactive: bool,
    /// Whether a new rule may be made: the rules are listed and the account can hold one.
    pub can_add: bool,
    /// What runs.
    pub work: Option<RulesWork>,
    /// Whether the rows, New and Refresh are held: work runs, waits, or the editor is open. The
    /// core refuses what they would send meanwhile.
    pub held: bool,
    /// Whether the account picker is held: a change is written or waits, or the editor is open.
    pub picker_held: bool,
    /// What the last change came to, until the next starts.
    pub outcome: Option<RulesOutcome>,
    /// Whether the editor is open.
    pub editor_open: bool,
    /// Once the editor has closed: the key of the rule it saved or was opened on, which takes
    /// focus back; `None` gives it to New.
    pub focus_after_editor: Option<String>,
}

#[path = "rules_editor.rs"]
mod editor;

pub use editor::{
    RuleActionRowView, RuleConditionRowView, RuleEditorView, RuleValueRefusal, RuleValueView,
};
