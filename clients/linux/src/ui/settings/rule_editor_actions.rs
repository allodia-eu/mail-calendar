//! The rule editor's actions: a row per action with its kind, the folder it files into and the
//! addresses it sends mail on to, each with its own refusal.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{RuleActionRow, RuleEditor, RuleEditorChange, RuleLabel, RulePart};

use super::{
    ActionFields, Change, Value,
    widgets::{
        add_button, error_line, kind_picker, list_row, offered, picker, position, refusal_line,
        remove_button, row_column, sends, spacer, text_field,
    },
    words::{self, Removes},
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
    let (offered, split) = offered(&row.kinds, &record.expert_action_kinds, row.kind);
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
    let needs_label = error_line();
    needs_label.set_text(l10n::rules_needs_label());
    if row.takes_labels {
        label_pickers(&column, &key("label"), at, row, record, change);
        column.append(&needs_label);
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
            needs_label,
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

/// One picker for each label the row applies, then Add label where the core says one more may
/// go on. A picker offers the account's labels no other picker of the row holds; while it holds
/// none, or one the account no longer lists, its first entry says what it holds instead, and
/// picking that changes nothing.
fn label_pickers(
    column: &gtk::Box,
    key: &str,
    at: u32,
    row: &RuleActionRow,
    record: &RuleEditor,
    change: &Change,
) {
    for (index, label) in row.labels.iter().enumerate() {
        let position = u32::try_from(index).unwrap_or(u32::MAX);
        let offered = label_choices(&record.labels, &row.labels, label);
        let ids = offered
            .iter()
            .map(|offered| offered.id.clone())
            .collect::<Vec<_>>();
        let names = offered
            .iter()
            .map(|offered| offered.name.as_str())
            .collect::<Vec<_>>();
        let held = (!label.chosen || !label.known).then(|| unchosen_label(label));
        let first = usize::from(held.is_some());
        let names = held
            .iter()
            .map(String::as_str)
            .chain(names)
            .collect::<Vec<_>>();
        let selected = if first == 1 {
            0
        } else {
            ids.iter().position(|id| *id == label.id).unwrap_or(0)
        };
        let send = change.clone();
        let field = picker(
            &names,
            selected,
            &format!("{key}-{index}"),
            Some(l10n::rules_choose_label()),
            move |picked| {
                if picked != selected
                    && let Some(id) = picked.checked_sub(first).and_then(|at| ids.get(at))
                {
                    send(RuleEditorChange::SetLabel {
                        row: at,
                        label: position,
                        id: id.clone(),
                    });
                }
            },
        );
        field.set_hexpand(true);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.append(&field);
        if row.can_remove_label {
            line.append(&remove_button(
                &format!("{key}-remove-{index}"),
                &words::remove(Removes::Label, index),
                change,
                RuleEditorChange::RemoveLabel {
                    row: at,
                    label: position,
                },
            ));
        }
        column.append(&line);
    }
    if row.can_add_label {
        column.append(&add_button(
            l10n::rules_add_label(),
            &format!("{key}-add"),
            change,
            RuleEditorChange::AddLabel { row: at },
        ));
    }
}

/// The labels a picker offers: the account's, except those another picker of the row holds.
fn label_choices<'a>(
    all: &'a [RuleLabel],
    held: &[RuleLabel],
    own: &RuleLabel,
) -> Vec<&'a RuleLabel> {
    all.iter()
        .filter(|label| {
            label.id == own.id
                || !held
                    .iter()
                    .any(|other| other.chosen && other.id == label.id)
        })
        .collect()
}

/// What a picker says while it holds no label the account lists: the name of the one a rule read
/// from the server names that the account no longer has, or "Choose a label".
fn unchosen_label(label: &RuleLabel) -> String {
    if label.chosen {
        label.name.clone()
    } else {
        l10n::rules_choose_label().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use mailcal_bindings::{RuleLabel, Swatch};

    use super::{label_choices, unchosen_label};
    use crate::l10n;

    fn label(id: &str, chosen: bool) -> RuleLabel {
        let swatch = || Swatch {
            background: "#eeeeee".to_owned(),
            text: "#111111".to_owned(),
            border: "#cccccc".to_owned(),
        };
        RuleLabel {
            id: id.to_owned(),
            name: id.to_owned(),
            known: true,
            chosen,
            coloured: false,
            colour: None,
            light: swatch(),
            dark: swatch(),
        }
    }

    #[test]
    fn a_picker_leaves_out_what_another_picker_of_the_row_holds() {
        let all = [label("a", true), label("b", true), label("c", true)];
        let held = [label("a", true), label("c", true)];
        let ids = |own: &RuleLabel| {
            label_choices(&all, &held, own)
                .iter()
                .map(|label| label.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&held[0]), ["a", "b"]);
        assert_eq!(ids(&held[1]), ["b", "c"]);
        assert_eq!(ids(&label("", false)), ["b"]);
    }

    #[test]
    fn a_picker_without_a_listed_label_says_what_it_holds() {
        assert_eq!(
            unchosen_label(&label("", false)),
            l10n::rules_choose_label()
        );
        assert_eq!(unchosen_label(&label("gone", true)), "gone");
    }
}
