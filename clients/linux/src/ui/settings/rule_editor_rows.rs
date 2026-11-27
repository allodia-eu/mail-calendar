//! The rule editor's form: the fields the record offers and nothing else (a field it leaves out
//! is one the account cannot keep), each condition, exception and action row with its kind, its
//! values and its own refusals, and what the account would not keep of the rule. Every control
//! sends one `RuleEditorChange`; the whole form is held by the record's `fields`.
//!
//! [`Fields`] keeps what is drawn in place on a read of the same shape: the text in each field,
//! put there only when it differs from what the field holds, and every line the core may change
//! under it.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    RuleConditionList, RuleEditor, RuleEditorChange, RuleLoss, RulePart, RuleValueRefusal,
};

use self::widgets::{error_line, sends, wrapped};
use super::words;
use crate::{l10n, ui::controls};

/// Sends one edit to the core.
pub(super) type Change = Rc<dyn Fn(RuleEditorChange)>;

/// Says why a field is refused, or that it is not.
type Refusal = Box<dyn Fn(Option<&str>)>;

/// A text field drawn in place, and where its refusal is said.
struct Value {
    field: gtk::Entry,
    refusal: Refusal,
    /// The refusal said last, so a new one is announced once, as it appears.
    said: Cell<Option<RuleValueRefusal>>,
}

impl Value {
    fn new(field: gtk::Entry, refusal: Refusal) -> Self {
        Self {
            field,
            refusal,
            said: Cell::new(None),
        }
    }

    fn update(&self, text: &str, refusal: Option<RuleValueRefusal>, quiet: &Cell<bool>) {
        if self.field.text() != text {
            quiet.set(true);
            self.field.set_text(text);
            quiet.set(false);
        }
        (self.refusal)(refusal.map(words::refusal));
        if let Some(said) = refusal.filter(|_| self.said.replace(refusal) != refusal) {
            self.field.announce(
                words::refusal(said),
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
    }
}

struct ConditionFields {
    header: Option<Value>,
    values: Vec<Value>,
    problems: gtk::Label,
}

struct ActionFields {
    needs_folder: gtk::Label,
    addresses: Vec<Value>,
    problems: gtk::Label,
}

/// What a read of the same shape changes in place.
pub(super) struct Fields {
    outcome: gtk::Label,
    /// The rules could not be read again since the editor opened.
    read_failure: gtk::Label,
    problems: gtk::Box,
    name: Option<Value>,
    conditions: Vec<ConditionFields>,
    exceptions: Vec<ConditionFields>,
    actions: Vec<ActionFields>,
    no_action: gtk::Label,
}

/// Draws `record` into `body`.
pub(super) fn draw(
    body: &gtk::Box,
    record: &RuleEditor,
    change: &Change,
    quiet: &Rc<Cell<bool>>,
) -> Fields {
    let outcome = error_line();
    body.append(&outcome);
    let read_failure = error_line();
    body.append(&read_failure);
    let problems = gtk::Box::new(gtk::Orientation::Vertical, 4);
    body.append(&problems);
    let form = gtk::Box::new(gtk::Orientation::Vertical, 18);
    controls::hold_field(&form, record.fields);
    body.append(&form);

    let general = adw::PreferencesGroup::new();
    let name = record
        .name
        .as_ref()
        .map(|_| name_row(&general, change, quiet));
    if let Some(on) = record.enabled {
        let change = change.clone();
        let row = controls::switch_row(
            l10n::rules_enabled(),
            None,
            on,
            record.fields,
            move |_, on| {
                change(RuleEditorChange::SetEnabled { enabled: on });
            },
        );
        row.set_widget_name("rule-enabled");
        general.add(&row);
    }
    if let Some(stop) = record.stop {
        let change = change.clone();
        let row = controls::switch_row(
            l10n::rules_stop(),
            None,
            stop,
            record.fields,
            move |_, on| {
                change(RuleEditorChange::SetStop { stop: on });
            },
        );
        row.set_widget_name("rule-stop");
        general.add(&row);
    }
    if name.is_some() || record.enabled.is_some() || record.stop.is_some() {
        form.append(&general);
    }

    let lists = conditions::Lists {
        record,
        change,
        quiet,
    };
    let conditions = lists.draw(&form, RuleConditionList::Conditions, &record.conditions);
    let exceptions = record
        .exceptions
        .as_ref()
        .map(|rows| lists.draw(&form, RuleConditionList::Exceptions, rows))
        .unwrap_or_default();

    let group = crate::ui::settings::group_titled(l10n::rules_actions_heading());
    if let Some(add) = widgets::add_control(
        l10n::rules_add_action(),
        "rule-a-add",
        record.add_action,
        change,
        RuleEditorChange::AddAction,
    ) {
        group.set_header_suffix(Some(&add));
    }
    let actions = record
        .actions
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let (widget, fields) = actions::action_row(index, row, record, change, quiet);
            group.add(&widget);
            fields
        })
        .collect();
    form.append(&group);
    let no_action = error_line();
    no_action.set_text(l10n::rules_no_action());
    form.append(&no_action);

    let fields = Fields {
        outcome,
        read_failure,
        problems,
        name,
        conditions,
        exceptions,
        actions,
        no_action,
    };
    fields.update(record, quiet);
    fields
}

impl Fields {
    /// Brings what is drawn in place to `record`, which has the shape the form was drawn from.
    pub(super) fn update(&self, record: &RuleEditor, quiet: &Cell<bool>) {
        match &record.outcome {
            Some(outcome) => {
                self.outcome.set_text(&words::outcome(outcome).join("\n"));
                self.outcome.set_visible(true);
            }
            None => self.outcome.set_visible(false),
        }
        match record.read_failure {
            Some(failure) => {
                let said = [l10n::rules_editor_read_failed(), words::failure(failure)];
                self.read_failure.set_text(&said.join("\n"));
                self.read_failure.set_visible(true);
            }
            None => self.read_failure.set_visible(false),
        }
        while let Some(child) = self.problems.first_child() {
            self.problems.remove(&child);
        }
        if !record.problems.is_empty() {
            self.problems
                .append(&wrapped(l10n::rules_problems_heading()));
            for whole in record
                .problems
                .iter()
                .filter(|loss| row_of(loss.part).is_none())
            {
                let line = wrapped(&words::loss(whole));
                line.add_css_class("error");
                self.problems.append(&line);
            }
        }
        self.problems.set_visible(!record.problems.is_empty());
        if let (Some(field), Some(text)) = (&self.name, &record.name) {
            field.update(text, record.name_refusal, quiet);
        }
        let lists = [
            (
                &self.conditions,
                record.conditions.as_slice(),
                RuleConditionList::Conditions,
            ),
            (
                &self.exceptions,
                record.exceptions.as_deref().unwrap_or_default(),
                RuleConditionList::Exceptions,
            ),
        ];
        for (fields, rows, list) in lists {
            for (index, (fields, row)) in fields.iter().zip(rows).enumerate() {
                if let (Some(field), Some(header)) = (&fields.header, &row.header) {
                    field.update(&header.text, header.refusal, quiet);
                }
                for (field, value) in fields.values.iter().zip(&row.values) {
                    field.update(&value.text, value.refusal, quiet);
                }
                said(
                    &fields.problems,
                    &record.problems,
                    Row::Condition(list, index),
                );
            }
        }
        for (index, (fields, row)) in self.actions.iter().zip(&record.actions).enumerate() {
            fields.needs_folder.set_visible(row.needs_folder);
            for (field, value) in fields.addresses.iter().zip(&row.addresses) {
                field.update(&value.text, value.refusal, quiet);
            }
            said(&fields.problems, &record.problems, Row::Action(index));
        }
        self.no_action.set_visible(record.no_action);
    }
}

/// A row a problem names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Condition(RuleConditionList, usize),
    Action(usize),
}

fn row_of(part: RulePart) -> Option<Row> {
    let at = |index: u32| usize::try_from(index).unwrap_or(usize::MAX);
    match part {
        RulePart::Condition { index } => {
            Some(Row::Condition(RuleConditionList::Conditions, at(index)))
        }
        RulePart::Exception { index } => {
            Some(Row::Condition(RuleConditionList::Exceptions, at(index)))
        }
        RulePart::Action { index } => Some(Row::Action(at(index))),
        _ => None,
    }
}

/// Says beside a row what the account would not keep of it.
fn said(line: &gtk::Label, problems: &[RuleLoss], row: Row) {
    let reasons = problems
        .iter()
        .filter(|loss| row_of(loss.part) == Some(row))
        .map(|loss| words::loss_reason(loss.reason))
        .collect::<Vec<_>>();
    line.set_text(&reasons.join("\n"));
    line.set_visible(!reasons.is_empty());
}

fn name_row(group: &adw::PreferencesGroup, change: &Change, quiet: &Rc<Cell<bool>>) -> Value {
    let row = adw::ActionRow::new();
    row.set_use_markup(false);
    row.set_title(l10n::rules_name());
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(l10n::rules_name_placeholder()));
    // The row labels itself from its title and cannot lend that to the entry.
    entry.update_property(&[gtk::accessible::Property::Label(l10n::rules_name())]);
    entry.set_valign(gtk::Align::Center);
    entry.set_hexpand(true);
    entry.set_widget_name("rule-name");
    sends(&entry, change, quiet, |name| RuleEditorChange::SetName {
        name,
    });
    row.add_suffix(&entry);
    group.add(&row);
    let refused = row.downgrade();
    Value::new(
        entry,
        Box::new(move |said| {
            if let Some(row) = refused.upgrade() {
                row.set_subtitle(said.unwrap_or_default());
            }
        }),
    )
}

#[path = "rule_editor_actions.rs"]
mod actions;
#[path = "rule_editor_conditions.rs"]
mod conditions;
#[path = "rule_editor_widgets.rs"]
mod widgets;

#[cfg(test)]
#[path = "rule_editor_rows_tests.rs"]
pub(crate) mod tests;
