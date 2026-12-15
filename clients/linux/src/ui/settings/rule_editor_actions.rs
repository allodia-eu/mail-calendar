//! The rule editor's actions: a row per action with its kind, the folder it files into and the
//! addresses it sends mail on to, each with its own refusal.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{RuleActionKind, RuleActionRow, RuleEditor, RuleEditorChange, RulePart};

use super::{
    ActionFields, Change, Value,
    widgets::{
        add_button, error_line, kind_picker, list_row, offered, picker, position, refusal_line,
        remove_button, row_column, sends, spacer, text_field,
    },
    words::{self, Removes},
};
use crate::l10n;

/// The kinds the core offers `row`, without Apply label unless the row is one: its label picker
/// is not drawn here yet, so no row is offered a change to it.
pub(super) fn drawable_kinds(kinds: &[RuleActionKind], own: RuleActionKind) -> Vec<RuleActionKind> {
    kinds
        .iter()
        .copied()
        .filter(|kind| *kind != RuleActionKind::ApplyLabel || own == *kind)
        .collect()
}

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
    let kinds = drawable_kinds(&row.kinds, row.kind);
    let (offered, split) = offered(&kinds, &record.expert_action_kinds, row.kind);
    let labels = offered
        .iter()
        .map(|kind| words::action_kind(*kind))
        .collect::<Vec<_>>();
    let current = row.kind;
    let part = words::part(RulePart::Action { index: at });
    line.append(&kind_picker(
        &labels[..split],
        &labels[split..],
        position(&offered, &current),
        &key("kind"),
        &part,
        {
            let change = change.clone();
            move |picked| {
                if let Some(&kind) = offered.get(picked).filter(|kind| **kind != current) {
                    change(RuleEditorChange::SetActionKind { row: at, kind });
                }
            }
        },
    ));
    if row.takes_folder {
        line.append(&folder_picker(&key("folder"), at, row, record, change));
    }
    line.append(&spacer());
    line.append(&remove_button(
        &key("remove"),
        &words::remove(Removes::Action, index),
        change,
        RuleEditorChange::RemoveAction { row: at },
    ));
    column.append(&line);
    let needs_folder = error_line();
    needs_folder.set_text(l10n::rules_needs_folder());
    column.append(&needs_folder);
    if row.destructive {
        let warning = gtk::Label::new(Some(l10n::rules_action_delete_warning()));
        warning.set_wrap(true);
        warning.set_xalign(0.0);
        warning.add_css_class("warning");
        warning.set_widget_name(&key("warning"));
        column.append(&warning);
    }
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
                    &words::remove(Removes::Address, address_index),
                    change,
                    RuleEditorChange::RemoveAddress { row: at, address },
                ));
            }
            column.append(&field);
            let (refusal, said) = refusal_line(&entry);
            column.append(&said);
            Value::new(entry, refusal)
        })
        .collect::<Vec<_>>();
    if row.can_add_address {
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
/// depth. While the row holds none the account lists, the first entry says what it holds instead:
/// the path or the role a rule read from the server files into, a folder the account no longer
/// has, or "Choose a folder" ([`words::unchosen_folder`]); picking it changes nothing. Once a
/// folder is chosen it is gone, so the picker can never show no folder while the row holds one.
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
    let chosen = row
        .folder
        .as_ref()
        .and_then(|chosen| keys.iter().position(|key| key == chosen));
    let holds = chosen.is_none().then(|| words::unchosen_folder(row));
    let first = usize::from(holds.is_some());
    let labels = holds
        .iter()
        .chain(&labels)
        .map(String::as_str)
        .collect::<Vec<_>>();
    let selected = chosen.map_or(0, |index| index + first);
    let change = change.clone();
    picker(
        &labels,
        selected,
        key,
        Some(l10n::rules_choose_folder()),
        move |picked| {
            if picked != selected
                && let Some(folder) = picked.checked_sub(first).and_then(|index| keys.get(index))
            {
                change(RuleEditorChange::SetFolder {
                    row: at,
                    folder: folder.clone(),
                });
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use mailcal_bindings::RuleActionKind;

    use super::drawable_kinds;

    #[test]
    fn apply_label_is_offered_to_no_row_while_its_picker_is_not_drawn() {
        let kinds = [RuleActionKind::Flag, RuleActionKind::ApplyLabel];
        assert_eq!(
            drawable_kinds(&kinds, RuleActionKind::Flag),
            [RuleActionKind::Flag]
        );
        assert_eq!(drawable_kinds(&kinds, RuleActionKind::ApplyLabel), kinds);
    }
}
