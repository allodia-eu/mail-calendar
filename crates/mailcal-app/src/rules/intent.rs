//! What Settings → Rules asks of the core (`docs/mail-rules.md`). A rule is named by the id its
//! row carries, which names it in one listing only: an id from a listing read since names
//! nothing, and the intent does nothing.

use mailcal_rules::mail_rules::{
    RuleActionKind, RuleConditionKind, RuleSizeUnit, RuleTextOperator,
};

/// Which of the editor's two condition lists a change is to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleConditionList {
    /// The conditions.
    Conditions,
    /// The exceptions.
    Exceptions,
}

/// A change to the rule being edited. Applied at once; a change naming a row or a value that is
/// not there does nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleEditorChange {
    /// Sets the name.
    SetName {
        /// As typed.
        name: String,
    },
    /// Switches the rule on or off.
    SetEnabled {
        /// Whether it runs.
        enabled: bool,
    },
    /// Sets whether later rules run on mail it matched.
    SetStop {
        /// Whether they do not.
        stop: bool,
    },
    /// Sets whether any condition suffices.
    SetMatchAny {
        /// Whether one does.
        match_any: bool,
    },
    /// Adds a row of the first kind offered.
    AddCondition {
        /// To which list.
        list: RuleConditionList,
    },
    /// Removes a row.
    RemoveCondition {
        /// From which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
    },
    /// Sets a row's kind; text typed stays when both kinds compare text.
    SetConditionKind {
        /// Which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
        /// The kind.
        kind: RuleConditionKind,
    },
    /// Sets a row's operator.
    SetOperator {
        /// Which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
        /// The operator.
        operator: RuleTextOperator,
    },
    /// Sets the unit of a size row's number.
    SetSizeUnit {
        /// Which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
        /// The unit.
        unit: RuleSizeUnit,
    },
    /// Sets a header row's field name.
    SetHeader {
        /// Which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
        /// As typed.
        name: String,
    },
    /// Adds an empty value to a text row.
    AddValue {
        /// Which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
    },
    /// Sets a value.
    SetValue {
        /// Which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
        /// Which value.
        value: usize,
        /// As typed.
        text: String,
    },
    /// Removes a value; the last one stays.
    RemoveValue {
        /// Which list.
        list: RuleConditionList,
        /// Which row.
        row: usize,
        /// Which value.
        value: usize,
    },
    /// Adds an action of the first kind offered.
    AddAction,
    /// Removes an action.
    RemoveAction {
        /// Which row.
        row: usize,
    },
    /// Sets an action's kind; the folder or the addresses stay when both kinds have them.
    SetActionKind {
        /// Which row.
        row: usize,
        /// The kind.
        kind: RuleActionKind,
    },
    /// Sets an action's folder, by the key the editor's folder list gives it.
    SetFolder {
        /// Which row.
        row: usize,
        /// The folder's key.
        folder: String,
    },
    /// Chooses the label at `label` of an action that applies labels, by the id the editor's
    /// label list gives it; an id the list does not hold changes nothing.
    SetLabel {
        /// Which row.
        row: usize,
        /// Which label of the row.
        label: usize,
        /// The label's id.
        id: String,
    },
    /// Adds a picker with no label chosen to an action that applies labels.
    AddLabel {
        /// Which row.
        row: usize,
    },
    /// Removes a label; the last one stays.
    RemoveLabel {
        /// Which row.
        row: usize,
        /// Which label of the row.
        label: usize,
    },
    /// Adds an empty address to an action that sends mail on.
    AddAddress {
        /// Which row.
        row: usize,
    },
    /// Sets an address.
    SetAddress {
        /// Which row.
        row: usize,
        /// Which address.
        address: usize,
        /// As typed.
        text: String,
    },
    /// Removes an address; the last one stays.
    RemoveAddress {
        /// Which row.
        row: usize,
        /// Which address.
        address: usize,
    },
}

/// What Settings → Rules asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesIntent {
    /// The page opened: every account is asked again whether it offers rules, and the selected
    /// account's rules are read again.
    Opened,
    /// Shows another account's rules, reading them when they have not been.
    SelectAccount {
        /// The account's id.
        account: String,
    },
    /// Reads the selected account's rules again.
    Refresh,
    /// Switches a rule on or off, and writes the rules.
    Toggle {
        /// The row's id.
        rule: String,
    },
    /// Moves a rule one place earlier, and writes the rules.
    MoveUp {
        /// The row's id.
        rule: String,
    },
    /// Moves a rule one place later, and writes the rules.
    MoveDown {
        /// The row's id.
        rule: String,
    },
    /// Deletes a rule, once the client has confirmed it, and writes the rules.
    Delete {
        /// The row's id.
        rule: String,
    },
    /// Opens the editor on a rule.
    Edit {
        /// The row's id.
        rule: String,
    },
    /// Opens the editor on a new rule.
    New,
    /// Opens the editor on a new rule made from a message: a From condition on its sender and,
    /// unless it is in the Inbox, a Move to folder action on the folder it is in. Offered only
    /// where the message's account offers rules ([`App::rules_offered`](crate::App)); the page
    /// then shows that account.
    NewFromMessage {
        /// The message's account.
        account: String,
        /// The message's provider key.
        key: String,
    },
    /// Changes the rule being edited.
    Change(RuleEditorChange),
    /// Writes the rule being edited. Refused while the editor's `save_asks` is set.
    Save,
    /// Writes the rule being edited, the person having answered what `save_asks` asked.
    SaveConfirmed,
    /// Closes the editor without writing.
    Cancel,
}
