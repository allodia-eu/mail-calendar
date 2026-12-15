//! Settings → Rules as the core decides it (`docs/mail-rules.md`): the accounts, the selected
//! account's rules with every control on them, and what the last change came to. A client draws
//! this and words every kind from the catalog; it keeps no rule of its own about any of it.

use crate::{ControlState, FolderRole};

/// Whether an account offers mail rules, as far as the core knows. A client draws it beside the
/// account in the picker, and the page draws the selected account's [`RulesListState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RulesOffer {
    /// Its server keeps rules this app can read.
    Offered,
    /// It keeps none this app can reach: a server without ManageSieve, a shared mailbox.
    NotOffered,
    /// Its mailbox is not connected.
    NotConnected,
    /// Not asked yet: the page asks every account when it opens.
    NotKnownYet,
}

/// An account in the page's picker, in the account order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RulesAccount {
    /// What `RulesIntent::SelectAccount` names it by.
    pub account_id: String,
    /// Its address: the label a person reads.
    pub email: String,
    pub offer: RulesOffer,
}

/// Why the rules could not be read or written. The client words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RulesFailure {
    /// The server did not answer; Try again may help.
    Unreachable,
    /// The server refused the account's sign-in.
    SignIn,
    /// The server refused this account its rules: a permission the sign-in lacks.
    NotPermitted,
    /// The account has no room for the rules.
    StorageFull,
    /// The server refused the rules as written: too large, or a part it will not hold.
    NotAccepted,
    /// Anything else.
    Failed,
}

/// What the page shows for the selected account, in place of its rules where they are not
/// listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RulesListState {
    /// No account is used for mail: the page says so, with nothing to pick.
    NoAccounts,
    /// Being read for the first time, or the account not connected yet: the platform's spinner.
    Loading,
    /// Its mailbox is not connected.
    NotConnected,
    /// It offers no rules: the page says so, and offers nothing.
    NotOffered,
    /// The read failed, for this reason; the page's `refresh` tries again.
    Failed { failure: RulesFailure },
    /// Listed: the rows are its rules, and none means it has none.
    Listed,
}

/// Which mail a condition tests. The client words each kind from the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleConditionKind {
    /// The sender's address.
    From,
    /// An address in To.
    To,
    /// An address in Cc.
    Cc,
    /// An address in To or Cc.
    ToOrCc,
    Subject,
    /// The text body.
    Body,
    /// A header field the row names.
    Header,
    /// The account's own address is in To or Cc.
    SentToMe,
    HasAttachment,
    /// Larger than the row's one value, in KB.
    LargerThan,
    /// Smaller than the row's one value, in KB.
    SmallerThan,
    /// The sender marked it important.
    ImportanceHigh,
    /// The sender marked it unimportant.
    ImportanceLow,
}

/// How a condition's text is compared with its values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleTextOperator {
    /// It contains one of the values.
    Contains,
    /// It is one of the values.
    Is,
    /// It has the words of one of the values, matched as whole words: how Gmail compares a sender
    /// and a subject. Worded `rules_operator_words`.
    Words,
}

/// The unit a size condition's number is in. Worded `rules_kilobytes` and `rules_megabytes` on a
/// picker, `rules_size_kb` and `rules_size_mb` in a summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleSizeUnit {
    /// Kilobytes of 1024 bytes.
    Kb,
    /// Megabytes of 1024 kilobytes.
    Mb,
}

/// What an action does. The client words each kind from the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleActionKind {
    /// Moves the message to the row's folder.
    MoveToFolder,
    /// Files a copy in the row's folder and leaves the message where it is.
    CopyToFolder,
    MoveToTrash,
    MarkRead,
    Flag,
    /// Applies the row's labels to it and leaves it where it is.
    ApplyLabel,
    MarkImportanceHigh,
    MarkImportanceLow,
    /// Sends it on to the row's addresses and keeps it.
    Forward,
    /// Sends it on to the row's addresses and keeps no copy in the account.
    Redirect,
    /// Deletes it for good, not to Trash.
    Delete,
}

/// A folder a rule files into, as the account lists it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleFolder {
    /// The folder's key, which `RuleEditorChange::SetFolder` names it by.
    pub key: String,
    /// Its own name, which the editor's folder picker draws indented by `depth`; a client draws a
    /// role's own name instead where `role` is set.
    pub name: String,
    /// Its name with the folders it sits inside, as the folder pane nests it (`Archive / 2025`):
    /// what a rule's summary draws, so two folders of one name are told apart. A client draws a
    /// role's own name instead where `role` is set.
    pub path: String,
    pub role: Option<FolderRole>,
    /// How deep it is filed, for an indent.
    pub depth: u32,
}

/// One condition of a rule, as its row summarises it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleConditionSummary {
    /// Its kind; `None` for a part this app cannot show, which the client says as such.
    pub kind: Option<RuleConditionKind>,
    /// How its text is compared, for a kind that compares text.
    pub operator: Option<RuleTextOperator>,
    /// The header field's name, for [`RuleConditionKind::Header`].
    pub header: Option<String>,
    /// Its values, any one of which matches; for a size, its number as text.
    pub values: Vec<String>,
    /// For a size kind, the unit its one value is in.
    pub size_unit: Option<RuleSizeUnit>,
    /// For a size kind, its number in `size_unit`, for the unit's count wording.
    pub size_amount: Option<u64>,
}

/// One action of a rule, as its row summarises it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleActionSummary {
    /// Its kind; `None` for a part this app cannot show.
    pub kind: Option<RuleActionKind>,
    /// It files into a folder: the client words `folder`, else `folder_path`, else "a folder this
    /// account no longer has".
    pub takes_folder: bool,
    /// The folder it files into, for a folder kind, where the account lists it.
    pub folder: Option<RuleFolder>,
    /// Where `folder` is `None` for a folder kind: the folder's path as the rule names it, which
    /// the client shows as it is.
    pub folder_path: Option<String>,
    /// Where `folder` is `None` for a folder kind: the role the rule files into by, where no
    /// single folder of the account holds it (Gmail's archive), which the client names as it
    /// names that role's folder. With `folder_path` also `None`: "a folder this account no
    /// longer has".
    pub folder_role: Option<FolderRole>,
    /// The addresses it sends mail on to.
    pub addresses: Vec<String>,
    /// The labels it applies, in the order of their ids: each drawn as a label is elsewhere
    /// (a chip, or plain text where `coloured` is false), by `name`.
    pub labels: Vec<RuleLabel>,
}

/// A label a rule applies, drawn in a summary or an editor row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleLabel {
    /// The label's id, which `RuleEditorChange::SetLabel` names it by; empty on an editor row with
    /// no label chosen yet.
    pub id: String,
    /// The whole name. For a label the account does not list (`known` false: deleted since, or
    /// made elsewhere) it is the id's text after its prefix, which stays savable as it was read.
    pub name: String,
    /// Whether the account's list holds it.
    pub known: bool,
    /// Whether a label is chosen: `false` on an editor row waiting for one.
    pub chosen: bool,
    /// Whether the label has a colour of its own; when false the swatches are neutral and a
    /// client may draw it as plain text.
    pub coloured: bool,
    /// The colour as a picker selects it, `#rrggbb`; `None` when not `coloured`.
    pub colour: Option<String>,
    /// How to draw it in a light theme.
    pub light: crate::Swatch,
    /// How to draw it in a dark theme.
    pub dark: crate::Swatch,
}

/// What a rule does, part by part.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleSummary {
    /// Whether any one condition suffices, rather than all of them.
    pub match_any: bool,
    /// None: every message.
    pub conditions: Vec<RuleConditionSummary>,
    /// Mail any of these hold for is left alone.
    pub exceptions: Vec<RuleConditionSummary>,
    pub actions: Vec<RuleActionSummary>,
    /// Whether no later rule runs on mail this one matched.
    pub stop: bool,
}

/// One rule, in the order the server applies them. Each control is `None` where the rule does
/// not offer it, so the client draws nothing there; one that is offered is drawn through the
/// client's control components (`docs/waiting.md`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleRow {
    /// What a `RulesIntent` names the rule by, for as long as this listing stands.
    pub id: String,
    /// The same across reads for as long as the rule says the same: what a client keeps list
    /// identity and focus by. Never sent in an intent; `id` is.
    pub key: String,
    /// Its name, where the server keeps one and it has one. The delete question names it
    /// (`rules_delete_title_named`) where it is set, and is `rules_delete_title` where not.
    pub name: Option<String>,
    /// What it does; `None` for a rule kept only as the server's own text, which the client
    /// says was made elsewhere.
    pub summary: Option<RuleSummary>,
    /// Whether it runs; a rule switched off is drawn so. While its `toggle` runs, the position
    /// being written; if the write fails, the server's again, and the outcome says why.
    pub enabled: bool,
    /// The server marks it in error: it may not run as written.
    pub in_error: bool,
    /// Made elsewhere: the editor cannot show it whole, so it is never opened there.
    pub made_elsewhere: bool,
    /// The server lets nothing change it; it offers no control.
    pub read_only: bool,
    /// The switch: running while its change is written.
    pub toggle: Option<ControlState>,
    /// Opens the editor on it.
    pub edit: Option<ControlState>,
    /// Moves it one place earlier; held on the first rule.
    pub move_up: Option<ControlState>,
    /// Moves it one place later; held on the last rule.
    pub move_down: Option<ControlState>,
    /// Deletes it, once the client has confirmed it.
    pub delete: Option<ControlState>,
}

/// A part of a rule, by position: what a problem or a loss names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RulePart {
    /// The whole rule.
    Rule,
    /// How its conditions combine.
    Mode,
    Condition {
        index: u32,
    },
    Exception {
        index: u32,
    },
    Action {
        index: u32,
    },
    Stop,
    /// Whether it runs.
    Enabled,
    Name,
    /// Its place in the order.
    Order,
}

/// Why a part of a rule would not be, or was not, kept as written. The client words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleLossReason {
    /// The account's rules cannot say it.
    NotExpressible,
    /// The account keeps it with a difference.
    Approximated,
    /// The folder it names is not on the account.
    MissingFolder,
    /// The account will not send mail on there: too many addresses, or one it has not verified.
    ForwardNotAllowed,
    /// Over one of the account's limits.
    LimitExceeded,
    /// The account reads a label beside an archive as a move into that label, so an action of
    /// the pair cannot be kept as written (Gmail). Worded `rules_loss_label_beside_archive`.
    LabelBesideArchive,
    /// The server marks the rule in error.
    InError,
    /// A rule kept only as another kind of server's text.
    OtherServer,
    /// The server was asked to store it and did not.
    NotWritten,
    /// Stored anew beside the rule it was read as, which could not be removed: both run.
    LeftBeside,
}

/// One part lost, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct RuleLoss {
    pub part: RulePart,
    pub reason: RuleLossReason,
}

/// How much of a rule the account kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleKept {
    Whole,
    /// Without a part: it does less.
    Reduced,
    /// Stored switched off.
    Disabled,
    /// None of it.
    NotKept,
}

/// A rule a write did not keep whole.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleReceiptRow {
    /// Its position among the rules written, from 0: "rule 3" is position 2.
    pub position: u32,
    pub name: Option<String>,
    pub kept: RuleKept,
    pub losses: Vec<RuleLoss>,
}

/// Which change to the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RulesChangeKind {
    /// The editor's Save.
    Save,
    Toggle,
    MoveUp,
    MoveDown,
    Delete,
}

/// What a change came to. The client words it where the person is: in the editor for a save
/// the editor stays open for, on the page otherwise.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RulesResult {
    /// Written. An empty `not_kept` needs no words; otherwise each row says which rule lost
    /// what.
    Saved { not_kept: Vec<RuleReceiptRow> },
    /// The rules changed elsewhere since they were read, so nothing was written and they were
    /// read again. A save's editor stays open, and `edited` says what became of its rule; a row
    /// change says `Untouched`.
    ChangedElsewhere { edited: RuleElsewhere },
    /// The request went out and no answer came, so it may have been written. The rules were
    /// read again, and the editor closed.
    MayHaveSaved,
    /// Not written, for this reason. A save's editor stays open.
    Refused { failure: RulesFailure },
    /// Not written: the account the editor was open on was removed or is no longer used for mail,
    /// so the editor closed. Said on the page.
    AccountGone,
}

/// What became of the rule being edited when the rules changed elsewhere. The client words it in
/// the editor beside "the rules were changed elsewhere".
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleElsewhere {
    /// It is there as it was read, or the editor makes a new rule: Save writes the edit.
    Untouched,
    /// It was changed elsewhere (switched off, renamed, or its conditions or actions changed)
    /// and found again: Save replaces it with the version in the editor.
    Changed,
    /// It was removed elsewhere: Save adds it as a new rule.
    Removed,
}

/// The one thing a client offers beside a failed read, where something other than Try again can
/// help.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RulesRemedy {
    /// The account signs in through its provider and the grant lacks the permission its rules
    /// need: sign it in again as its page does, with `AccountPageIntent::SignIn { account:
    /// selected, adding: [], redirect_uri }` and the browser sign-in that follows
    /// (`BrowserSignIn`). The page reads the rules again once the account connects.
    SignInAgain,
}

/// The last change and what it came to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RulesOutcome {
    /// Grows with each change: a client says each outcome once.
    pub serial: u64,
    pub change: RulesChangeKind,
    pub result: RulesResult,
    /// A confirmation that needs no reading: written, and every rule kept whole. A client shows
    /// it as a toast or snackbar that takes no layout space. Every other outcome (refused,
    /// changed elsewhere, may have saved, account gone, saved with a rule not kept whole) stays
    /// in its place on the page or the editor until the next outcome is known.
    pub transient: bool,
}

/// Settings → Rules (pulled after `Surface::Rules` and `Surface::Settings`). Read from memory, so
/// a UI thread may ask it. The page is present whatever the accounts: one that offers no rules
/// says so.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RulesPage {
    /// Every account used for mail, in the account order: the picker.
    pub accounts: Vec<RulesAccount>,
    /// The account shown, which the picker names: `None` only while no account is used for mail.
    /// Until the person chooses one it is the first that offers rules, and the first used for mail
    /// while the accounts are being asked.
    pub selected: Option<String>,
    /// The picker: held while a change is written or waits, or the editor is open.
    pub picker: ControlState,
    pub state: RulesListState,
    /// The selected account's rules, while `state` is `Listed`.
    pub rules: Vec<RuleRow>,
    /// The rules are stored and do not run (a Sieve script that is not the active one): the page
    /// says so. This app never switches them on or off.
    pub inactive: bool,
    /// Opens the editor on a new rule; `None` where none can be made.
    pub add: Option<ControlState>,
    /// Reads the rules again, and is Try again after a failed read: running while a read runs.
    pub refresh: ControlState,
    /// Offered beside a failed read where Try again cannot help.
    pub remedy: Option<RulesRemedy>,
    /// What the last change came to, until the next one's is known: a change starting leaves it
    /// in place, so nothing below it moves. Drawn as a toast where it is `transient`.
    pub outcome: Option<RulesOutcome>,
    /// The editor is open (`MailcalApp::rule_editor`): a client draws it in place of the page.
    pub editor_open: bool,
    /// Once the editor has closed: the `key` of the row that takes focus back, the rule the
    /// editor saved or was opened on; `None` gives focus to New (a new rule cancelled, or none).
    pub focus_after_editor: Option<String>,
    /// The editor has closed and where focus goes is not settled: the save's work still runs. A
    /// client takes the decision only once this is false, and until then gives focus to nothing.
    pub focus_pending: bool,
}
