//! The pieces the rule editor's rows are built from. Only a list's "add" draws a `ControlState` of
//! its own, through the control components; the rest is held with the whole form by `fields`.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{ControlState, RuleEditorChange};

use super::{Change, Refusal};
use crate::{
    l10n,
    ui::{controls, icons},
};

/// Any condition or all of them, as two choices of one group.
pub(super) fn mode(any: bool, fields: ControlState, change: &Change) -> gtk::Box {
    let choices = gtk::Box::new(gtk::Orientation::Vertical, 6);
    choices.set_margin_top(8);
    choices.set_margin_bottom(8);
    choices.set_margin_start(12);
    let pick = |match_any: bool| {
        let change = change.clone();
        move |on: bool| {
            if on {
                change(RuleEditorChange::SetMatchAny { match_any });
            }
        }
    };
    let all = controls::check(l10n::rules_match_all(), !any, fields, pick(false));
    all.set_widget_name("rule-mode-all");
    let some = controls::check(l10n::rules_match_any(), any, fields, pick(true));
    some.set_widget_name("rule-mode-any");
    some.set_group(Some(&all));
    choices.append(&all);
    choices.append(&some);
    choices
}

/// A list of `labels` that tells `picked` the position the person picked. Named `name` where
/// the item it shows does not say what it is for.
pub(super) fn picker(
    labels: &[&str],
    selected: usize,
    key: &str,
    name: Option<&str>,
    picked: impl Fn(usize) + 'static,
) -> gtk::DropDown {
    let dropdown = gtk::DropDown::from_strings(labels);
    dropdown.set_selected(u32::try_from(selected).unwrap_or_default());
    dropdown.set_valign(gtk::Align::Center);
    dropdown.set_widget_name(key);
    if let Some(name) = name {
        dropdown.update_property(&[gtk::accessible::Property::Label(name)]);
    }
    dropdown.connect_selected_notify(move |dropdown| picked(dropdown.selected() as usize));
    dropdown
}

pub(super) fn position<T: PartialEq>(items: &[T], item: &T) -> usize {
    items
        .iter()
        .position(|candidate| candidate == item)
        .unwrap_or_default()
}

pub(super) fn text_field(name: &str, key: &str) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(name));
    entry.update_property(&[gtk::accessible::Property::Label(name)]);
    entry.set_hexpand(true);
    entry.set_widget_name(key);
    entry
}

/// Sends what the field holds on every change the person makes; never what the editor put in it.
pub(super) fn sends(
    field: &impl IsA<gtk::Editable>,
    change: &Change,
    quiet: &Rc<Cell<bool>>,
    make: impl Fn(String) -> RuleEditorChange + 'static,
) {
    let (change, quiet) = (change.clone(), quiet.clone());
    field.connect_changed(move |field| {
        if !quiet.get() {
            change(make(field.text().to_string()));
        }
    });
}

pub(super) fn add_button(
    label: &str,
    key: &str,
    change: &Change,
    sent: RuleEditorChange,
) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    // Drawn with its frame, so its edge lines up with the field above it, as a flat button's text
    // sits inside its padding and would not.
    button.set_halign(gtk::Align::Start);
    button.set_valign(gtk::Align::Center);
    button.set_widget_name(key);
    let change = change.clone();
    button.connect_clicked(move |_| change(sent.clone()));
    button
}

/// A list's "add", drawn from the core's state for it; nothing where the record offers none.
pub(super) fn add_control(
    label: &str,
    key: &str,
    state: Option<ControlState>,
    change: &Change,
    sent: RuleEditorChange,
) -> Option<gtk::Button> {
    let change = change.clone();
    let button = controls::button(label, state?, false, move || change(sent.clone()));
    button.add_css_class("flat");
    button.set_widget_name(key);
    Some(button)
}

/// Removes a row or a field, named by what it removes: "Remove value 2".
pub(super) fn remove_button(
    key: &str,
    name: &str,
    change: &Change,
    sent: RuleEditorChange,
) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icons::REMOVE);
    button.set_tooltip_text(Some(name));
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button.set_widget_name(key);
    let change = change.clone();
    button.connect_clicked(move |_| change(sent.clone()));
    button
}

/// The line under `field` that says why it is refused, and what sets it. The field is described
/// by it, so assistive technology reads the refusal with the field.
pub(super) fn refusal_line(field: &gtk::Entry) -> (Refusal, gtk::Label) {
    let line = error_line();
    field.update_relation(&[gtk::accessible::Relation::DescribedBy(&[line
        .upcast_ref::<gtk::Accessible>(
    )])]);
    let said = line.clone();
    (
        Box::new(move |refusal| {
            said.set_text(refusal.unwrap_or_default());
            said.set_visible(refusal.is_some());
        }),
        line,
    )
}

pub(super) fn error_line() -> gtk::Label {
    let line = wrapped("");
    line.add_css_class("error");
    line.set_visible(false);
    line
}

pub(super) fn wrapped(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label
}

pub(super) fn note_row(text: &str) -> gtk::Label {
    let label = wrapped(text);
    label.add_css_class("dim-label");
    label.set_margin_top(8);
    label.set_margin_bottom(8);
    label.set_margin_start(12);
    label
}

pub(super) fn spacer() -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    spacer
}

pub(super) fn row_column() -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.set_margin_top(8);
    column.set_margin_bottom(8);
    column.set_margin_start(12);
    column.set_margin_end(12);
    column
}

pub(super) fn list_row(column: &gtk::Box) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_child(Some(column));
    row
}
