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

/// Any condition or all of them, as the When heading's choice: "All of these", "Any of these".
pub(super) fn mode(any: bool, change: &Change) -> gtk::DropDown {
    let labels = [l10n::rules_summary_all_of(), l10n::rules_summary_any_of()];
    let change = change.clone();
    picker(
        &labels,
        usize::from(any),
        "rule-mode",
        Some(l10n::rules_part_mode()),
        move |picked| {
            let match_any = picked == 1;
            if match_any != any {
                change(RuleEditorChange::SetMatchAny { match_any });
            }
        },
    )
}

/// A section's heading line: its glyph, its title, and what `suffixes` add at its end.
pub(super) fn heading(icon: &str, title: &str, suffixes: &[gtk::Widget]) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    // The title says it; the glyph is for the eye alone.
    let glyph = gtk::Image::builder()
        .icon_name(icon)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    line.append(&glyph);
    let label = gtk::Label::new(Some(title));
    label.add_css_class("heading");
    label.set_xalign(0.0);
    line.append(&label);
    line.append(&spacer());
    for suffix in suffixes {
        line.append(suffix);
    }
    line
}

/// A kind picker: the kinds offered up front, then under "More options" those `more` names, as a
/// section of their own. `picked` is told the position the person picked, counted over both.
pub(super) fn kind_picker(
    up_front: &[&str],
    more: &[&str],
    selected: usize,
    key: &str,
    name: &str,
    picked: impl Fn(usize) + 'static,
) -> gtk::DropDown {
    if more.is_empty() {
        return picker(up_front, selected, key, Some(name), picked);
    }
    let sections = gtk::gio::ListStore::new::<gtk::StringList>();
    sections.append(&gtk::StringList::new(up_front));
    sections.append(&gtk::StringList::new(more));
    let flat = gtk::FlattenListModel::new(Some(sections));
    let words = gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        None::<&gtk::Expression>,
        "string",
    );
    let dropdown = gtk::DropDown::new(Some(flat), Some(words));
    let headers = gtk::SignalListItemFactory::new();
    headers.connect_setup(|_, item| {
        if let Some(header) = item.downcast_ref::<gtk::ListHeader>() {
            let label = gtk::Label::new(None);
            label.add_css_class("dim-label");
            label.set_xalign(0.0);
            header.set_child(Some(&label));
        }
    });
    headers.connect_bind(|_, item| {
        if let Some(header) = item.downcast_ref::<gtk::ListHeader>()
            && let Some(label) = header.child().and_downcast::<gtk::Label>()
        {
            // The kinds up front need no heading of their own.
            label.set_text(l10n::rules_more_options());
            label.set_visible(header.start() > 0);
        }
    });
    dropdown.set_header_factory(Some(&headers));
    finish(&dropdown, selected, key, Some(name), picked);
    dropdown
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
    finish(&dropdown, selected, key, name, picked);
    dropdown
}

fn finish(
    dropdown: &gtk::DropDown,
    selected: usize,
    key: &str,
    name: Option<&str>,
    picked: impl Fn(usize) + 'static,
) {
    dropdown.set_selected(u32::try_from(selected).unwrap_or_default());
    dropdown.set_valign(gtk::Align::Center);
    dropdown.set_widget_name(key);
    if let Some(name) = name {
        dropdown.update_property(&[gtk::accessible::Property::Label(name)]);
    }
    dropdown.connect_selected_notify(move |dropdown| picked(dropdown.selected() as usize));
}

/// The kinds a picker offers, the row's own first where it is not offered, those up front before
/// those under More options (`expert`); and how many are up front. A row already of an expert kind
/// keeps it, under More options.
pub(super) fn offered<K: Copy + PartialEq>(
    kinds: &[K],
    expert: &[K],
    current: K,
) -> (Vec<K>, usize) {
    let mut all = kinds.to_vec();
    if !all.contains(&current) {
        all.insert(0, current);
    }
    let (more, up_front): (Vec<K>, Vec<K>) =
        all.into_iter().partition(|kind| expert.contains(kind));
    let split = up_front.len();
    (up_front.into_iter().chain(more).collect(), split)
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
    let button = gtk::Button::from_icon_name(icons::REMOVE_PART);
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
