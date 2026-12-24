//! The rule being edited, as typed: every field a string or a kind, so a value the account would
//! refuse can still be on screen while the person corrects it. A row read from the server keeps
//! the part it was read as until it is changed, so an untouched row is written back exactly.

use engine_api::{Action, CalendarAddress, Condition, RuleName};
use mailcal_rules::mail_rules::{
    RuleActionKind, RuleConditionKind, RuleSizeUnit, RuleTextOperator, RuleValueRefusal,
};

use super::{RuleConditionList, RuleEditorChange, labels};

/// One condition or exception row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ConditionRow {
    pub(super) kind: RuleConditionKind,
    pub(super) operator: RuleTextOperator,
    /// The header field's name, for [`RuleConditionKind::Header`].
    pub(super) header: String,
    pub(super) values: Vec<String>,
    /// The unit a size kind's number is in; unused by any other kind.
    pub(super) unit: RuleSizeUnit,
    /// Which values are not typed in yet.
    pub(super) fresh: Fresh,
    /// Whether the header field's name is not typed in yet.
    pub(super) header_fresh: bool,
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
            unit: RuleSizeUnit::Kb,
            fresh: Fresh::new(usize::from(takes_values(kind))),
            header_fresh: true,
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
    /// The ids (text) of the labels, for a kind that applies them; an empty one is not chosen yet.
    pub(super) labels: Vec<String>,
    pub(super) addresses: Vec<String>,
    /// Which addresses are not typed in yet.
    pub(super) fresh: Fresh,
    /// A row just added and not touched since (no kind chosen, no folder set): it does not say
    /// it needs a folder yet.
    pub(super) pristine: bool,
    /// The action the row was read as, until it is changed.
    pub(super) original: Option<Action>,
}

impl ActionRow {
    /// A fresh row of `kind`: one empty address for a kind that sends mail on, one label not
    /// chosen for a kind that applies them.
    pub(super) fn new(kind: RuleActionKind) -> Self {
        Self {
            kind,
            folder: None,
            labels: kind.names_label().then(String::new).into_iter().collect(),
            addresses: kind.sends_on().then(String::new).into_iter().collect(),
            fresh: Fresh::new(usize::from(kind.sends_on())),
            pristine: true,
            original: None,
        }
    }
}

/// Which fields of a row the person has not typed in yet: a fresh field holds its refusal back,
/// so a row just added is not drawn as an error. A field past the end counts as typed, so a row
/// read from the server marks none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Fresh(Vec<bool>);

impl Fresh {
    /// `count` fields, none typed in.
    fn new(count: usize) -> Self {
        Self(vec![true; count])
    }

    /// Whether the field at `at` is not typed in yet.
    pub(super) fn is_fresh(&self, at: usize) -> bool {
        self.0.get(at).copied().unwrap_or(false)
    }

    /// A field added after the `len` already there.
    fn added(&mut self, len: usize) {
        self.0.resize(len, false);
        self.0.push(true);
    }

    fn typed(&mut self, at: usize) {
        if let Some(fresh) = self.0.get_mut(at) {
            *fresh = false;
        }
    }

    fn removed(&mut self, at: usize) {
        if at < self.0.len() {
            self.0.remove(at);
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
    /// The ids (text) of the labels a rule may apply on the account.
    pub(super) labels: Vec<String>,
    /// Whether a rule applies at most one label.
    pub(super) one_label: bool,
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
                    let fresh = std::mem::take(&mut row.fresh);
                    *row = ConditionRow::new(kind, operator);
                    if keep {
                        row.values = values;
                        row.fresh = fresh;
                    }
                }
            }
            RuleEditorChange::SetOperator {
                list,
                row,
                operator,
            } => edit_condition(self.list(list), row, |row| row.operator = operator),
            RuleEditorChange::SetSizeUnit { list, row, unit } => {
                edit_condition(self.list(list), row, |row| row.unit = unit);
            }
            RuleEditorChange::SetHeader { list, row, name } => {
                edit_condition(self.list(list), row, |row| {
                    row.header = name;
                    row.header_fresh = false;
                });
            }
            RuleEditorChange::AddValue { list, row } => {
                edit_condition(self.list(list), row, |row| {
                    if row.kind.is_text() {
                        row.fresh.added(row.values.len());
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
                row.fresh.typed(value);
            }),
            RuleEditorChange::RemoveValue { list, row, value } => {
                edit_condition(self.list(list), row, |row| {
                    remove(&mut row.values, &mut row.fresh, value);
                });
            }
            RuleEditorChange::AddAction => {
                if let Some(kind) = defaults.action
                    && !self.refuses_kind(kind, None)
                {
                    self.actions.push(ActionRow::new(kind));
                }
            }
            RuleEditorChange::RemoveAction { row } => {
                if row < self.actions.len() {
                    self.actions.remove(row);
                }
            }
            RuleEditorChange::SetActionKind { row, kind } => {
                if self.refuses_kind(kind, Some(row)) {
                    return;
                }
                if let Some(row) = self.actions.get_mut(row) {
                    let (folder, addresses) =
                        (row.folder.take(), std::mem::take(&mut row.addresses));
                    let fresh = std::mem::take(&mut row.fresh);
                    let (folders, sends) = (row.kind.names_folder(), row.kind.sends_on());
                    *row = ActionRow::new(kind);
                    row.pristine = false;
                    if folders && kind.names_folder() {
                        row.folder = folder;
                    }
                    if sends && kind.sends_on() {
                        row.addresses = addresses;
                        row.fresh = fresh;
                    }
                }
            }
            RuleEditorChange::SetFolder { row, folder } => {
                edit_action(&mut self.actions, row, |row| row.folder = Some(folder));
            }
            RuleEditorChange::SetLabel { row, label, id } => {
                if defaults.labels.contains(&id) {
                    edit_action(&mut self.actions, row, |row| {
                        let held_elsewhere = row
                            .labels
                            .iter()
                            .enumerate()
                            .any(|(at, held)| at != label && labels::same(held, &id));
                        if row.kind.names_label() && !held_elsewhere {
                            set(&mut row.labels, label, id);
                        }
                    });
                }
            }
            RuleEditorChange::AddLabel { row } => edit_action(&mut self.actions, row, |row| {
                if row.kind.names_label()
                    && labels::can_add(&row.labels, &defaults.labels, defaults.one_label)
                {
                    row.labels.push(String::new());
                }
            }),
            RuleEditorChange::RemoveLabel { row, label } => {
                edit_action(&mut self.actions, row, |row| {
                    if row.labels.len() > 1 && label < row.labels.len() {
                        row.labels.remove(label);
                    }
                });
            }
            RuleEditorChange::AddAddress { row } => edit_action(&mut self.actions, row, |row| {
                if row.kind.sends_on() {
                    row.fresh.added(row.addresses.len());
                    row.addresses.push(String::new());
                }
            }),
            RuleEditorChange::SetAddress { row, address, text } => {
                edit_action(&mut self.actions, row, |row| {
                    set(&mut row.addresses, address, text);
                    row.fresh.typed(address);
                });
            }
            RuleEditorChange::RemoveAddress { row, address } => {
                edit_action(&mut self.actions, row, |row| {
                    remove(&mut row.addresses, &mut row.fresh, address);
                });
            }
        }
    }

    /// Whether a row `except` (none: a new one) may not be of `kind`: a rule applies its labels
    /// in one row, so a second row of the kind is refused where one holds them already.
    pub(super) fn refuses_kind(&self, kind: RuleActionKind, except: Option<usize>) -> bool {
        kind.names_label()
            && self
                .actions
                .iter()
                .enumerate()
                .any(|(at, row)| Some(at) != except && row.kind.names_label())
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
        row.pristine = false;
        row.original = None;
    }
}

fn set(values: &mut [String], at: usize, text: String) {
    if let Some(value) = values.get_mut(at) {
        *value = text;
    }
}

/// Removes the value at `at`, never the last one: a row that takes values keeps a field.
fn remove(values: &mut Vec<String>, fresh: &mut Fresh, at: usize) {
    if values.len() > 1 && at < values.len() {
        values.remove(at);
        fresh.removed(at);
    }
}

/// Whether a row of `kind` has value fields.
pub(super) fn takes_values(kind: RuleConditionKind) -> bool {
    kind.is_text() || kind.is_size()
}

/// Why a condition value of `kind` is refused.
pub(super) fn value_refusal(
    kind: RuleConditionKind,
    unit: RuleSizeUnit,
    value: &str,
) -> Option<RuleValueRefusal> {
    if kind.is_size() {
        return size_bytes(value, unit)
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

/// A size field's number, or `None` when it is not a whole number above zero that fits in bytes
/// in `unit`.
pub(super) fn size_amount(value: &str, unit: RuleSizeUnit) -> Option<u64> {
    let amount = value.trim().parse::<u64>().ok()?;
    unit.to_bytes(amount).map(|_| amount)
}

/// A size field's bytes in `unit`, under the same terms as [`size_amount`].
pub(super) fn size_bytes(value: &str, unit: RuleSizeUnit) -> Option<u64> {
    unit.to_bytes(value.trim().parse::<u64>().ok()?)
}

/// Whether a field of `draft` the person changed is refused, typed in yet or not: what holds
/// Save. A row read from the server and not changed is written back as read.
pub(super) fn refused(draft: &Draft) -> bool {
    let condition = |row: &ConditionRow| {
        row.original.is_none()
            && ((row.kind == RuleConditionKind::Header && header_refusal(&row.header).is_some())
                || row
                    .values
                    .iter()
                    .any(|value| value_refusal(row.kind, row.unit, value).is_some()))
    };
    draft
        .conditions
        .iter()
        .chain(&draft.exceptions)
        .any(condition)
        || draft.actions.iter().any(|row| {
            row.original.is_none()
                && row
                    .addresses
                    .iter()
                    .any(|value| address_refusal(value).is_some())
        })
}
