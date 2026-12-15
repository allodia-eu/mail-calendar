//! What Settings → Rules sends, nested behind one `Intent::Rules` variant as the other families
//! are (`docs/mail-rules.md`). Every intent returns at once: what reaches the network runs off the
//! caller's thread, and the page says what runs and what it came to.

use mailcal_app::rules::{
    RuleConditionList as AppList, RuleEditorChange as AppChange, RulesIntent as AppIntent,
};

use super::records::{RuleActionKind, RuleConditionKind, RuleSizeUnit, RuleTextOperator};

/// Which of the editor's two condition lists a change is to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleConditionList {
    Conditions,
    Exceptions,
}

/// One edit in the open editor, sent as it is made. Rows and values are named by their index in
/// the editor record; an index that is not there does nothing.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RuleEditorChange {
    SetName {
        name: String,
    },
    SetEnabled {
        enabled: bool,
    },
    SetStop {
        stop: bool,
    },
    SetMatchAny {
        match_any: bool,
    },
    /// Adds a row of the list's first offered kind.
    AddCondition {
        list: RuleConditionList,
    },
    RemoveCondition {
        list: RuleConditionList,
        row: u32,
    },
    /// Sets a row's kind; what was typed stays when both kinds compare text.
    SetConditionKind {
        list: RuleConditionList,
        row: u32,
        kind: RuleConditionKind,
    },
    SetOperator {
        list: RuleConditionList,
        row: u32,
        operator: RuleTextOperator,
    },
    /// Sets the unit of a size row's number.
    SetSizeUnit {
        list: RuleConditionList,
        row: u32,
        unit: RuleSizeUnit,
    },
    /// Sets a header row's field name.
    SetHeader {
        list: RuleConditionList,
        row: u32,
        name: String,
    },
    AddValue {
        list: RuleConditionList,
        row: u32,
    },
    SetValue {
        list: RuleConditionList,
        row: u32,
        value: u32,
        text: String,
    },
    /// Removes a value; the last one stays.
    RemoveValue {
        list: RuleConditionList,
        row: u32,
        value: u32,
    },
    /// Adds an action of the first offered kind.
    AddAction,
    RemoveAction {
        row: u32,
    },
    /// Sets an action's kind; the folder or the addresses stay when both kinds have them.
    SetActionKind {
        row: u32,
        kind: RuleActionKind,
    },
    /// Sets an action's folder, by a key from the editor's `folders`.
    SetFolder {
        row: u32,
        folder: String,
    },
    /// Chooses the label at `label` of an action row that applies labels, by an id from the
    /// editor's `labels`; any other id changes nothing.
    SetLabel {
        row: u32,
        label: u32,
        id: String,
    },
    /// Adds a label picker, with none chosen, to an action row that applies labels.
    AddLabel {
        row: u32,
    },
    /// Removes a label; the last one stays.
    RemoveLabel {
        row: u32,
        label: u32,
    },
    AddAddress {
        row: u32,
    },
    SetAddress {
        row: u32,
        address: u32,
        text: String,
    },
    /// Removes an address; the last one stays.
    RemoveAddress {
        row: u32,
        address: u32,
    },
}

/// What Settings → Rules asks. A rule is named by its row's `id`; an id from a listing read
/// since names nothing, and the intent does nothing. A control the page holds sends nothing, and
/// an intent sent anyway while a change is written is dropped.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RulesIntent {
    /// Shows another account's rules, reading them when they have not been.
    SelectAccount {
        account: String,
    },
    /// Reads the selected account's rules again; Try again after a failed read.
    Refresh,
    /// Switches a rule on or off, and writes the rules.
    Toggle {
        rule: String,
    },
    MoveUp {
        rule: String,
    },
    MoveDown {
        rule: String,
    },
    /// Deletes a rule once the client has asked the person, and writes the rules.
    Delete {
        rule: String,
    },
    /// Opens the editor on a rule.
    Edit {
        rule: String,
    },
    /// Opens the editor on a new rule, added after the others when saved.
    New,
    /// Opens the editor on a new rule made from a message: its sender as a From condition and,
    /// unless it is in the Inbox, the folder it is in as a Move to folder action. Offered where
    /// `MailcalApp::rules_offered(account)`; the page then shows that account, and Settings →
    /// Rules is where a client draws the editor.
    NewFromMessage {
        account: String,
        key: String,
    },
    /// An edit in the open editor.
    Change {
        change: RuleEditorChange,
    },
    /// Writes the open editor's rule. The editor closes once the account kept it, and stays open
    /// with its `outcome` otherwise. Sent while Save is held for a refused field (a keyboard
    /// shortcut), it writes nothing and every refusal shows, typed in or not. `confirmed` says
    /// the person answered what the editor's `save_asks` asked; without it such a save is
    /// refused.
    Save {
        confirmed: bool,
    },
    /// Closes the editor without writing.
    Cancel,
}

fn index(at: u32) -> usize {
    usize::try_from(at).unwrap_or(usize::MAX)
}

impl From<RuleConditionList> for AppList {
    fn from(list: RuleConditionList) -> Self {
        match list {
            RuleConditionList::Conditions => Self::Conditions,
            RuleConditionList::Exceptions => Self::Exceptions,
        }
    }
}

impl From<RuleEditorChange> for AppChange {
    fn from(change: RuleEditorChange) -> Self {
        use RuleEditorChange as C;
        match change {
            C::SetName { name } => Self::SetName { name },
            C::SetEnabled { enabled } => Self::SetEnabled { enabled },
            C::SetStop { stop } => Self::SetStop { stop },
            C::SetMatchAny { match_any } => Self::SetMatchAny { match_any },
            C::AddCondition { list } => Self::AddCondition { list: list.into() },
            C::RemoveCondition { list, row } => Self::RemoveCondition {
                list: list.into(),
                row: index(row),
            },
            C::SetConditionKind { list, row, kind } => Self::SetConditionKind {
                list: list.into(),
                row: index(row),
                kind: kind.into(),
            },
            C::SetOperator {
                list,
                row,
                operator,
            } => Self::SetOperator {
                list: list.into(),
                row: index(row),
                operator: operator.into(),
            },
            C::SetSizeUnit { list, row, unit } => Self::SetSizeUnit {
                list: list.into(),
                row: index(row),
                unit: unit.into(),
            },
            C::SetHeader { list, row, name } => Self::SetHeader {
                list: list.into(),
                row: index(row),
                name,
            },
            C::AddValue { list, row } => Self::AddValue {
                list: list.into(),
                row: index(row),
            },
            C::SetValue {
                list,
                row,
                value,
                text,
            } => Self::SetValue {
                list: list.into(),
                row: index(row),
                value: index(value),
                text,
            },
            C::RemoveValue { list, row, value } => Self::RemoveValue {
                list: list.into(),
                row: index(row),
                value: index(value),
            },
            C::AddAction => Self::AddAction,
            C::RemoveAction { row } => Self::RemoveAction { row: index(row) },
            C::SetActionKind { row, kind } => Self::SetActionKind {
                row: index(row),
                kind: kind.into(),
            },
            C::SetFolder { row, folder } => Self::SetFolder {
                row: index(row),
                folder,
            },
            C::SetLabel { row, label, id } => Self::SetLabel {
                row: index(row),
                label: index(label),
                id,
            },
            C::AddLabel { row } => Self::AddLabel { row: index(row) },
            C::RemoveLabel { row, label } => Self::RemoveLabel {
                row: index(row),
                label: index(label),
            },
            C::AddAddress { row } => Self::AddAddress { row: index(row) },
            C::SetAddress { row, address, text } => Self::SetAddress {
                row: index(row),
                address: index(address),
                text,
            },
            C::RemoveAddress { row, address } => Self::RemoveAddress {
                row: index(row),
                address: index(address),
            },
        }
    }
}

impl From<RulesIntent> for AppIntent {
    fn from(intent: RulesIntent) -> Self {
        match intent {
            RulesIntent::SelectAccount { account } => Self::SelectAccount { account },
            RulesIntent::Refresh => Self::Refresh,
            RulesIntent::Toggle { rule } => Self::Toggle { rule },
            RulesIntent::MoveUp { rule } => Self::MoveUp { rule },
            RulesIntent::MoveDown { rule } => Self::MoveDown { rule },
            RulesIntent::Delete { rule } => Self::Delete { rule },
            RulesIntent::Edit { rule } => Self::Edit { rule },
            RulesIntent::New => Self::New,
            RulesIntent::NewFromMessage { account, key } => Self::NewFromMessage { account, key },
            RulesIntent::Change { change } => Self::Change(change.into()),
            RulesIntent::Save { confirmed: false } => Self::Save,
            RulesIntent::Save { confirmed: true } => Self::SaveConfirmed,
            RulesIntent::Cancel => Self::Cancel,
        }
    }
}
