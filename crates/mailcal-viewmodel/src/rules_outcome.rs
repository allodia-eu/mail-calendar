//! What a change on Settings → Rules came to and what runs meanwhile (`docs/mail-rules.md`): the
//! parts of a rule an account did not keep, each rule a write did not keep whole, and the outcome
//! of the last change.

use super::RulesFailure;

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
    /// The account reads a label beside an archive as a move into that label: an action here
    /// is that pair, which it cannot keep as written (Gmail).
    LabelBesideArchive,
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
    /// Not written: the account the editor was open on was removed, or is no longer used for mail,
    /// so the editor closed.
    AccountGone,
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
    /// Whether it is a confirmation that needs no reading (written, every rule kept whole), which
    /// a client shows as a toast that takes no room; otherwise it stays on the page.
    pub transient: bool,
}

impl RulesOutcome {
    /// Whether `result` is a confirmation, shown briefly, rather than something to read.
    #[must_use]
    pub fn is_transient(result: &RulesResult) -> bool {
        matches!(result, RulesResult::Saved { not_kept } if not_kept.is_empty())
    }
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
