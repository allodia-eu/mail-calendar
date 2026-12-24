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

    /// Whether a client offers the kind under "More options" rather than up front: a test of a
    /// named header field. A row already of the kind is shown where it is.
    #[must_use]
    pub fn is_expert(self) -> bool {
        self == Self::Header
    }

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
    /// It has the words of one of the values, as a search matches whole words: how Gmail
    /// compares a sender and a subject.
    Words,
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
    /// Applies the row's labels to it, and leaves it where it is.
    ApplyLabel,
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
    pub const ALL: [Self; 11] = [
        Self::MoveToFolder,
        Self::CopyToFolder,
        Self::MoveToTrash,
        Self::MarkRead,
        Self::Flag,
        Self::ApplyLabel,
        Self::MarkImportanceHigh,
        Self::MarkImportanceLow,
        Self::Forward,
        Self::Redirect,
        Self::Delete,
    ];

    /// Whether a client offers the kind under "More options" rather than up front: a redirect,
    /// beside the common forward. A row already of the kind is shown where it is.
    #[must_use]
    pub fn is_expert(self) -> bool {
        self == Self::Redirect
    }

    /// Whether the kind deletes mail it matches for good, which the editor warns of beside the
    /// row and a save asks about first.
    #[must_use]
    pub fn is_destructive(self) -> bool {
        self == Self::Delete
    }

    /// Whether the kind names a folder.
    #[must_use]
    pub fn names_folder(self) -> bool {
        matches!(self, Self::MoveToFolder | Self::CopyToFolder)
    }

    /// Whether the kind applies labels.
    #[must_use]
    pub fn names_label(self) -> bool {
        self == Self::ApplyLabel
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
    /// Its own name, which the editor's picker draws indented by `depth`.
    pub name: String,
    /// Its name with the folders it sits inside, as the folder pane nests it (`Archive / 2025`),
    /// which a summary draws, so two folders of one name are told apart.
    pub path: String,
    /// Its role, which a client draws the role's own name and glyph for, in place of `name` or
    /// `path`.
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
    /// Its values, any of which matches: text, or for a size its number in `size_unit`.
    pub values: Vec<String>,
    /// For a size kind, the unit its one value is in.
    pub size_unit: Option<RuleSizeUnit>,
    /// For a size kind, its number in `size_unit`, for the unit's count wording.
    pub size_amount: Option<u64>,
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
    /// The labels it applies, in the order of their ids.
    pub labels: Vec<RuleLabel>,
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
    /// Its name, where the server keeps one and it has one. The delete question names it where
    /// it is set (`rules_delete_title_named`), and is `rules_delete_title` where not.
    pub name: Option<String>,
    /// What it does; `None` for a rule kept only as the server's own text.
    pub summary: Option<RuleSummary>,
    /// Whether it runs: while its switch is written or waits, the position being written.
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

/// Settings → Rules, as the core holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts the page draws, each on its own"
)]
pub struct RulesView {
    /// Every account used for mail, in the account order.
    pub accounts: Vec<RulesAccountRow>,
    /// The account shown, which the picker names: `None` only while no account is used for mail.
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
    /// Whether the rows, New and Refresh are held: a change is written or waits, the shown
    /// account's rules are read or wait to be, or the editor is open. The core refuses what they
    /// would send meanwhile.
    pub held: bool,
    /// Whether the account picker is held: a change is written or waits, or the editor is open.
    pub picker_held: bool,
    /// What the last change came to, until the next one's is known.
    pub outcome: Option<RulesOutcome>,
    /// Whether the editor is open.
    pub editor_open: bool,
    /// Once the editor has closed: the key of the rule it saved or was opened on, which takes
    /// focus back; `None` gives it to New. Only meaningful while `focus_pending` is clear.
    pub focus_after_editor: Option<String>,
    /// The editor has closed and where focus goes is not known yet: the save's work still runs,
    /// and the rules it writes are not listed. A client moves focus only once this is clear, and
    /// until then names neither a rule nor New.
    pub focus_pending: bool,
}

#[path = "mail_rules_editor.rs"]
mod editor;
#[path = "mail_rules_outcome.rs"]
mod outcome;
#[path = "mail_rules_size.rs"]
mod size;

pub use editor::{
    RuleActionRowView, RuleConditionRowView, RuleEditorView, RuleLabel, RuleSaveQuestion,
    RuleValueRefusal, RuleValueView,
};
pub use outcome::{
    RuleElsewhere, RuleKept, RuleLoss, RuleLossReason, RulePartView, RuleReceiptRow,
    RulesChangeKind, RulesOutcome, RulesResult, RulesWork,
};
pub use size::RuleSizeUnit;
