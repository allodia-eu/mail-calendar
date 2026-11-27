//! The rule editor's actions: a row per action with its kind, the folder it files into and the
//! addresses it sends mail on to, each with its own refusal.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{RuleActionRow, RuleEditor, RuleEditorChange, RulePart};

use super::{
    ActionFields, Change, Value,
    widgets::{
        add_button, error_line, list_row, picker, position, refusal_line, remove_button,
        row_column, sends, spacer, text_field,
    },
    words,
};
use crate::l10n;

pub(super) fn action_row(
    index: usize,
    row: &RuleActionRow,
    record: &RuleEditor,
    change: &Change,
    quiet: &Rc<Cell<bool>>,
) -> (gtk::ListBoxRow, ActionFields) {
    let key = |what: &str| format!("rule-a-{index}-{what}");
    let at = u32::try_from(index).unwrap_or(u32::MAX);
    let column = row_column();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mut offered = record.action_kinds.clone();
    if !offered.contains(&row.kind) {
        offered.insert(0, row.kind);
    }
    let labels = offered
        .iter()
        .map(|kind| words::action_kind(*kind))
        .collect::<Vec<_>>();
    let current = row.kind;
    let part = words::part(RulePart::Action { index: at });
    line.append(&picker(
        &labels,
        position(&offered, &current),
        &key("kind"),
        Some(&part),
        {
            let change = change.clone();
            move |picked| {
                if let Some(&kind) = offered.get(picked).filter(|kind| **kind != current) {
                    change(RuleEditorChange::SetActionKind { row: at, kind });
                }
            }
        },
    ));
    if words::names_folder(row.kind) {
        line.append(&folder_picker(&key("folder"), at, row, record, change));
    }
    line.append(&spacer());
    line.append(&remove_button(
        &key("remove"),
        change,
        RuleEditorChange::RemoveAction { row: at },
    ));
    column.append(&line);
    let needs_folder = error_line();
    needs_folder.set_text(l10n::rules_needs_folder());
    column.append(&needs_folder);
    let addresses = row
        .addresses
        .iter()
        .enumerate()
        .map(|(address_index, _)| {
            let address = u32::try_from(address_index).unwrap_or(u32::MAX);
            let entry = text_field(
                l10n::rules_address(),
                &key(&format!("address-{address_index}")),
            );
            entry.set_input_purpose(gtk::InputPurpose::Email);
            sends(&entry, change, quiet, move |text| {
                RuleEditorChange::SetAddress {
                    row: at,
                    address,
                    text,
                }
            });
            let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            field.append(&entry);
            if row.can_remove_address {
                field.append(&remove_button(
                    &key(&format!("remove-address-{address_index}")),
                    change,
                    RuleEditorChange::RemoveAddress { row: at, address },
                ));
            }
            column.append(&field);
            let (refusal, said) = refusal_line();
            column.append(&said);
            Value {
                field: entry.upcast(),
                refusal,
            }
        })
        .collect::<Vec<_>>();
    if !addresses.is_empty() {
        column.append(&add_button(
            l10n::rules_add_address(),
            &key("add-address"),
            change,
            RuleEditorChange::AddAddress { row: at },
        ));
    }
    let problems = error_line();
    column.append(&problems);
    (
        list_row(&column),
        ActionFields {
            needs_folder,
            addresses,
            problems,
        },
    )
}

/// An action's folder, from the editor's `folders` in the folder pane's order and indented by
/// depth, after "Choose a folder" while none is chosen.
fn folder_picker(
    key: &str,
    at: u32,
    row: &RuleActionRow,
    record: &RuleEditor,
    change: &Change,
) -> gtk::DropDown {
    let keys = record
        .folders
        .iter()
        .map(|folder| folder.key.clone())
        .collect::<Vec<_>>();
    let labels = record
        .folders
        .iter()
        .map(|folder| {
            format!(
                "{}{}",
                "    ".repeat(folder.depth as usize),
                words::folder(folder)
            )
        })
        .collect::<Vec<_>>();
    let labels = std::iter::once(l10n::rules_choose_folder())
        .chain(labels.iter().map(String::as_str))
        .collect::<Vec<_>>();
    let selected = row
        .folder
        .as_ref()
        .and_then(|chosen| keys.iter().position(|key| key == chosen))
        .map_or(0, |index| index + 1);
    let change = change.clone();
    picker(
        &labels,
        selected,
        key,
        Some(l10n::rules_choose_folder()),
        move |picked| {
            if picked != selected
                && let Some(folder) = picked.checked_sub(1).and_then(|index| keys.get(index))
            {
                change(RuleEditorChange::SetFolder {
                    row: at,
                    folder: folder.clone(),
                });
            }
        },
    )
}
