//! The rule editor's condition and exception lists: a row per condition with its kind, how it
//! compares, the header field it names and its values, each with its own refusal.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    RuleConditionKind, RuleConditionList, RuleConditionRow, RuleEditor, RuleEditorChange, RulePart,
    RuleSizeUnit,
};

use super::{
    Change, ConditionFields, Value,
    widgets::{
        add_button, add_control, error_line, heading, kind_picker, list_row, mode, note_row,
        offered, picker, position, refusal_line, remove_button, row_column, sends, spacer,
        text_field,
    },
    words::{self, Removes},
};
use crate::{l10n, ui::icons};

/// The condition lists, drawn alike.
pub(super) struct Lists<'a> {
    pub(super) record: &'a RuleEditor,
    pub(super) change: &'a Change,
    pub(super) quiet: &'a Rc<Cell<bool>>,
}

impl Lists<'_> {
    pub(super) fn draw(
        &self,
        form: &gtk::Box,
        list: RuleConditionList,
        rows: &[RuleConditionRow],
    ) -> Vec<ConditionFields> {
        let (title, icon, add, kinds, tag) = match list {
            RuleConditionList::Conditions => (
                l10n::rules_conditions_heading(),
                icons::RULE_WHEN,
                l10n::rules_add_condition(),
                &self.record.condition_kinds,
                "c",
            ),
            RuleConditionList::Exceptions => (
                l10n::rules_exceptions_heading(),
                icons::RULE_EXCEPT,
                l10n::rules_add_exception(),
                &self.record.exception_kinds,
                "e",
            ),
        };
        let state = match list {
            RuleConditionList::Conditions => self.record.add_condition,
            RuleConditionList::Exceptions => self.record.add_exception,
        };
        let key = format!("rule-{tag}-add");
        let sent = RuleEditorChange::AddCondition { list };
        let add = add_control(add, &key, state, self.change, sent);
        // No exception yet: its Add alone, with no heading over an empty section.
        if list == RuleConditionList::Exceptions && rows.is_empty() {
            if let Some(add) = add {
                add.set_halign(gtk::Align::Start);
                form.append(&add);
            }
            return Vec::new();
        }
        let mut suffixes = Vec::<gtk::Widget>::new();
        if list == RuleConditionList::Conditions
            && let Some(any) = self.record.match_any
        {
            suffixes.push(mode(any, self.change).upcast());
        }
        suffixes.extend(add.map(Cast::upcast));
        form.append(&heading(icon, title, &suffixes));
        let group = adw::PreferencesGroup::new();
        if list == RuleConditionList::Conditions && rows.is_empty() {
            group.add(&note_row(l10n::rules_no_conditions()));
        }
        let fields = rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let (widget, fields) = self.row(list, tag, index, row, kinds);
                group.add(&widget);
                fields
            })
            .collect();
        form.append(&group);
        fields
    }

    fn row(
        &self,
        list: RuleConditionList,
        tag: &str,
        index: usize,
        row: &RuleConditionRow,
        kinds: &[RuleConditionKind],
    ) -> (gtk::ListBoxRow, ConditionFields) {
        let (change, quiet) = (self.change, self.quiet);
        let key = |what: &str| format!("rule-{tag}-{index}-{what}");
        let at = u32::try_from(index).unwrap_or(u32::MAX);
        let column = row_column();
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let part = match list {
            RuleConditionList::Conditions => RulePart::Condition { index: at },
            RuleConditionList::Exceptions => RulePart::Exception { index: at },
        };
        let (offered, split) = offered(kinds, &self.record.expert_condition_kinds, row.kind);
        let labels = offered
            .iter()
            .map(|kind| words::condition_kind(*kind))
            .collect::<Vec<_>>();
        let current = row.kind;
        line.append(&kind_picker(
            &labels[..split],
            &labels[split..],
            position(&offered, &current),
            &key("kind"),
            &words::part(part),
            {
                let change = change.clone();
                move |picked| {
                    if let Some(&kind) = offered.get(picked).filter(|kind| **kind != current) {
                        change(RuleEditorChange::SetConditionKind {
                            list,
                            row: at,
                            kind,
                        });
                    }
                }
            },
        ));
        if row.operators.len() > 1 {
            let operators = row.operators.clone();
            let labels = operators
                .iter()
                .map(|operator| words::operator(*operator))
                .collect::<Vec<_>>();
            let drawn = row.operator;
            let selected = drawn.map_or(0, |operator| position(&operators, &operator));
            line.append(&picker(&labels, selected, &key("operator"), None, {
                let change = change.clone();
                move |picked| {
                    if let Some(&operator) = operators.get(picked).filter(|op| Some(**op) != drawn)
                    {
                        change(RuleEditorChange::SetOperator {
                            list,
                            row: at,
                            operator,
                        });
                    }
                }
            }));
        } else if let Some(operator) = row.operator {
            line.append(&gtk::Label::new(Some(words::operator(operator))));
        }
        let mut header_refusal = None;
        let header = row.header.as_ref().map(|_| {
            let entry = text_field(l10n::rules_header_name(), &key("header"));
            sends(&entry, change, quiet, move |name| {
                RuleEditorChange::SetHeader {
                    list,
                    row: at,
                    name,
                }
            });
            line.append(&entry);
            let (refusal, said) = refusal_line(&entry);
            header_refusal = Some(said);
            Value::new(entry, refusal)
        });
        line.append(&spacer());
        let removes = match list {
            RuleConditionList::Conditions => Removes::Condition,
            RuleConditionList::Exceptions => Removes::Exception,
        };
        line.append(&remove_button(
            &key("remove"),
            &words::remove(removes, index),
            change,
            RuleEditorChange::RemoveCondition { list, row: at },
        ));
        column.append(&line);
        if let Some(said) = header_refusal {
            column.append(&said);
        }
        let values = row
            .values
            .iter()
            .enumerate()
            .map(|(value_index, _)| {
                let value = u32::try_from(value_index).unwrap_or(u32::MAX);
                let entry = text_field(
                    if row.size_unit.is_some() {
                        l10n::rules_size()
                    } else {
                        l10n::rules_value()
                    },
                    &key(&format!("value-{value_index}")),
                );
                if row.size_unit.is_some() {
                    entry.set_input_purpose(gtk::InputPurpose::Digits);
                }
                sends(&entry, change, quiet, move |text| {
                    RuleEditorChange::SetValue {
                        list,
                        row: at,
                        value,
                        text,
                    }
                });
                let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                field.append(&entry);
                if let Some(current) = row.size_unit {
                    field.append(&unit_picker(list, at, current, &key("unit"), change));
                }
                if row.can_remove_value {
                    field.append(&remove_button(
                        &key(&format!("remove-value-{value_index}")),
                        &words::remove(Removes::Value, value_index),
                        change,
                        RuleEditorChange::RemoveValue {
                            list,
                            row: at,
                            value,
                        },
                    ));
                }
                column.append(&field);
                let (refusal, said) = refusal_line(&entry);
                column.append(&said);
                Value::new(entry, refusal)
            })
            .collect();
        if row.can_add_value {
            column.append(&add_button(
                l10n::rules_add_value(),
                &key("add-value"),
                change,
                RuleEditorChange::AddValue { list, row: at },
            ));
        }
        let problems = error_line();
        column.append(&problems);
        (
            list_row(&column),
            ConditionFields {
                header,
                values,
                problems,
            },
        )
    }
}

/// The unit a size's number is in, both units offered whatever the account.
fn unit_picker(
    list: RuleConditionList,
    row: u32,
    current: RuleSizeUnit,
    key: &str,
    change: &Change,
) -> gtk::DropDown {
    let units = [RuleSizeUnit::Kb, RuleSizeUnit::Mb];
    let labels = units.map(words::size_unit);
    let change = change.clone();
    picker(
        &labels,
        position(&units, &current),
        key,
        Some(l10n::rules_size_unit()),
        move |picked| {
            if let Some(&unit) = units.get(picked).filter(|unit| **unit != current) {
                change(RuleEditorChange::SetSizeUnit { list, row, unit });
            }
        },
    )
}
