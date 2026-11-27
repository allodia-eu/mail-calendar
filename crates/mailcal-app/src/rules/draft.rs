//! The rule being edited, as typed: every field a string or a kind, so a value the account would
//! refuse can still be on screen while the person corrects it. A row read from the server keeps
//! the part it was read as until it is changed, so an untouched row is written back exactly.

use engine_api::CalendarAddress;
use engine_core::rules::{Action, Condition, RuleName};
use mailcal_viewmodel::rules::{
    RuleActionKind, RuleConditionKind, RuleTextOperator, RuleValueRefusal,
};

use super::{RuleConditionList, RuleEditorChange};

/// One condition or exception row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ConditionRow {
    pub(super) kind: RuleConditionKind,
    pub(super) operator: RuleTextOperator,
    /// The header field's name, for [`RuleConditionKind::Header`].
    pub(super) header: String,
    pub(super) values: Vec<String>,
    /// The condition the row was read as, until it is changed.
    pub(super) original: Option<Condition>,
}

impl ConditionRow {
    /// A fresh row of `kind`, compared by `operator`: one empty value for a kind that takes
    /// values.
    pub(super) fn new(kind: RuleConditionKind, operator: RuleTextOperator) -> Self {
        Self {
            kind,
            operator,
            header: String::new(),
            values: takes_values(kind).then(String::new).into_iter().collect(),
            original: None,
        }
    }
}

/// One action row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ActionRow {
    pub(super) kind: RuleActionKind,
    /// The folder's key, for a kind that names one.
    pub(super) folder: Option<String>,
    pub(super) addresses: Vec<String>,
    /// The action the row was read as, until it is changed.
    pub(super) original: Option<Action>,
}

impl ActionRow {
    /// A fresh row of `kind`: one empty address for a kind that sends mail on.
    pub(super) fn new(kind: RuleActionKind) -> Self {
        Self {
            kind,
            folder: None,
            addresses: kind.sends_on().then(String::new).into_iter().collect(),
            original: None,
        }
    }
}

/// The rule as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Draft {
    pub(super) name: String,
    /// Whether the name is still the one read, which is written back exactly, spaces and all, so
    /// an untouched rule is copied rather than written anew.
    pub(super) read_name: ReadName,
    pub(super) enabled: bool,
    pub(super) stop: bool,
    pub(super) match_any: bool,
    pub(super) conditions: Vec<ConditionRow>,
    pub(super) exceptions: Vec<ConditionRow>,
    pub(super) actions: Vec<ActionRow>,
}

/// Where the name a save writes comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum ReadName {
    /// The name as read, none included, while the person has not changed it.
    AsRead(Option<RuleName>),
    /// What was typed: a new rule's, or one the person changed.
    #[default]
    Typed,
}

/// What a new row starts as: the first kind the account offers, and its first operator.
pub(super) struct Defaults {
    pub(super) condition: Option<(RuleConditionKind, RuleTextOperator)>,
    pub(super) exception: Option<(RuleConditionKind, RuleTextOperator)>,
    pub(super) action: Option<RuleActionKind>,
    /// The first operator the account offers for a kind, `Contains` where it offers none.
    pub(super) operator: Box<dyn Fn(RuleConditionKind) -> RuleTextOperator>,
}

impl Draft {
    /// Applies `change`; a change naming a row or a value that is not there does nothing.
    pub(super) fn apply(&mut self, change: RuleEditorChange, defaults: &Defaults) {
        match change {
            RuleEditorChange::SetName { name } => {
                self.name = name;
                self.read_name = ReadName::Typed;
            }
            RuleEditorChange::SetEnabled { enabled } => self.enabled = enabled,
            RuleEditorChange::SetStop { stop } => self.stop = stop,
            RuleEditorChange::SetMatchAny { match_any } => self.match_any = match_any,
            RuleEditorChange::AddCondition { list } => {
                let first = match list {
                    RuleConditionList::Conditions => defaults.condition,
                    RuleConditionList::Exceptions => defaults.exception,
                };
                if let Some((kind, operator)) = first {
                    self.list(list).push(ConditionRow::new(kind, operator));
                }
            }
            RuleEditorChange::RemoveCondition { list, row } => {
                let rows = self.list(list);
                if row < rows.len() {
                    rows.remove(row);
                }
            }
            RuleEditorChange::SetConditionKind { list, row, kind } => {
                let operator = (defaults.operator)(kind);
                if let Some(row) = self.list(list).get_mut(row) {
                    // Text stays text, so switching From to To keeps what was typed.
                    let keep = row.kind.is_text() && kind.is_text();
                    let values = std::mem::take(&mut row.values);
                    *row = ConditionRow::new(kind, operator);
                    if keep {
                        row.values = values;
                    }
                }
            }
            RuleEditorChange::SetOperator {
                list,
                row,
                operator,
            } => edit_condition(self.list(list), row, |row| row.operator = operator),
            RuleEditorChange::SetHeader { list, row, name } => {
                edit_condition(self.list(list), row, |row| row.header = name);
            }
            RuleEditorChange::AddValue { list, row } => {
                edit_condition(self.list(list), row, |row| {
                    if row.kind.is_text() {
                        row.values.push(String::new());
                    }
                });
            }
            RuleEditorChange::SetValue {
                list,
                row,
                value,
                text,
            } => edit_condition(self.list(list), row, |row| {
                set(&mut row.values, value, text);
            }),
            RuleEditorChange::RemoveValue { list, row, value } => {
                edit_condition(self.list(list), row, |row| remove(&mut row.values, value));
            }
            RuleEditorChange::AddAction => {
                if let Some(kind) = defaults.action {
                    self.actions.push(ActionRow::new(kind));
                }
            }
            RuleEditorChange::RemoveAction { row } => {
                if row < self.actions.len() {
                    self.actions.remove(row);
                }
            }
            RuleEditorChange::SetActionKind { row, kind } => {
                if let Some(row) = self.actions.get_mut(row) {
                    let (folder, addresses) =
                        (row.folder.take(), std::mem::take(&mut row.addresses));
                    let (folders, sends) = (row.kind.names_folder(), row.kind.sends_on());
                    *row = ActionRow::new(kind);
                    if folders && kind.names_folder() {
                        row.folder = folder;
                    }
                    if sends && kind.sends_on() {
                        row.addresses = addresses;
                    }
                }
            }
            RuleEditorChange::SetFolder { row, folder } => {
                edit_action(&mut self.actions, row, |row| row.folder = Some(folder));
            }
            RuleEditorChange::AddAddress { row } => edit_action(&mut self.actions, row, |row| {
                if row.kind.sends_on() {
                    row.addresses.push(String::new());
                }
            }),
            RuleEditorChange::SetAddress { row, address, text } => {
                edit_action(&mut self.actions, row, |row| {
                    set(&mut row.addresses, address, text);
                });
            }
            RuleEditorChange::RemoveAddress { row, address } => {
                edit_action(&mut self.actions, row, |row| {
                    remove(&mut row.addresses, address);
                });
            }
        }
    }

    fn list(&mut self, list: RuleConditionList) -> &mut Vec<ConditionRow> {
        match list {
            RuleConditionList::Conditions => &mut self.conditions,
            RuleConditionList::Exceptions => &mut self.exceptions,
        }
    }
}

/// Changes the condition at `row`, which forgets what it was read as.
fn edit_condition(rows: &mut [ConditionRow], row: usize, edit: impl FnOnce(&mut ConditionRow)) {
    if let Some(row) = rows.get_mut(row) {
        edit(row);
        row.original = None;
    }
}

/// Changes the action at `row`, which forgets what it was read as.
fn edit_action(rows: &mut [ActionRow], row: usize, edit: impl FnOnce(&mut ActionRow)) {
    if let Some(row) = rows.get_mut(row) {
        edit(row);
        row.original = None;
    }
}

fn set(values: &mut [String], at: usize, text: String) {
    if let Some(value) = values.get_mut(at) {
        *value = text;
    }
}

/// Removes the value at `at`, never the last one: a row that takes values keeps a field.
fn remove(values: &mut Vec<String>, at: usize) {
    if values.len() > 1 && at < values.len() {
        values.remove(at);
    }
}

/// Whether a row of `kind` has value fields.
pub(super) fn takes_values(kind: RuleConditionKind) -> bool {
    kind.is_text() || kind.is_size()
}

/// Why a condition value of `kind` is refused.
pub(super) fn value_refusal(kind: RuleConditionKind, value: &str) -> Option<RuleValueRefusal> {
    if kind.is_size() {
        return kilobytes(value)
            .is_none()
            .then_some(RuleValueRefusal::NotANumber);
    }
    text_refusal(value)
}

/// Why a text value is refused: empty, or holding a line break (or a NUL), which no rule
/// carries.
pub(super) fn text_refusal(value: &str) -> Option<RuleValueRefusal> {
    if value.trim().is_empty() {
        Some(RuleValueRefusal::Empty)
    } else if value.contains(['\r', '\n', '\0']) {
        Some(RuleValueRefusal::LineBreak)
    } else {
        None
    }
}

/// Why a header field's name is refused: a name is printable ASCII without a colon or a space.
pub(super) fn header_refusal(name: &str) -> Option<RuleValueRefusal> {
    let name = name.trim();
    if name.is_empty() {
        Some(RuleValueRefusal::Empty)
    } else if name
        .bytes()
        .any(|byte| !byte.is_ascii_graphic() || byte == b':')
    {
        Some(RuleValueRefusal::NotAHeaderName)
    } else {
        None
    }
}

/// Why an address mail is sent on to is refused.
pub(super) fn address_refusal(value: &str) -> Option<RuleValueRefusal> {
    text_refusal(value).or_else(|| {
        CalendarAddress::parse(value.trim())
            .is_err()
            .then_some(RuleValueRefusal::NotAnAddress)
    })
}

/// Why the name is refused: only a line break is, since an empty name is no name.
pub(super) fn name_refusal(name: &str) -> Option<RuleValueRefusal> {
    name.contains(['\r', '\n', '\0'])
        .then_some(RuleValueRefusal::LineBreak)
}

/// A size field's KB, or `None` when it is not a whole number above zero that fits in bytes.
pub(super) fn kilobytes(value: &str) -> Option<u64> {
    value
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|kb| *kb > 0 && kb.checked_mul(1024).is_some())
}
