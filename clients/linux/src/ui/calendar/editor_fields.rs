//! The event editor's own fields, as libadwaita boxed lists in GNOME Calendar's order: what and
//! where, then when, then which calendar. The sections beneath them (the video meeting, notes,
//! repeat, attendees) are their own modules'.

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;

use super::{
    editor::EventEditor,
    when::{When, WhenRows, append_when_rows},
};
use crate::l10n;

/// The fields a save reads.
pub(super) struct Fields {
    pub(super) title: adw::EntryRow,
    pub(super) location: adw::EntryRow,
    pub(super) all_day: adw::SwitchRow,
    pub(super) when: Option<WhenRows>,
    pub(super) calendar: gtk::DropDown,
}

impl Fields {
    pub(super) fn start(&self) -> String {
        self.when
            .as_ref()
            .map_or_else(String::new, |rows| rows.when.borrow().start_value())
    }

    pub(super) fn end(&self) -> String {
        self.when
            .as_ref()
            .map_or_else(String::new, |rows| rows.when.borrow().end_value())
    }
}

pub(super) fn append_fields(form: &gtk::Box, editor: &EventEditor, use_24_hour: bool) -> Fields {
    let what = adw::PreferencesGroup::new();
    let title = entry_row(l10n::event_title_label(), &editor.title);
    title.set_widget_name("event-title");
    what.add(&title);
    let location = entry_row(l10n::event_location(), &editor.location);
    what.add(&location);
    form.append(&what);
    // The caret opens where the work starts; the empty title on a new event, the same rule the
    // composer's To follows (docs/calendar.md, docs/contacts.md §4). Not on edit: the event already
    // has a title, and the dates are usually what the user came to change.
    //
    // Deferred to the row's `map`: the window is still being assembled, and `grab_focus` on a
    // widget with no window to take focus in answers `false` and does nothing: silently.
    if editor.editing.is_none() {
        title.connect_map(|row| {
            row.grab_focus();
        });
    }

    let when_group = adw::PreferencesGroup::new();
    let all_day = adw::SwitchRow::builder()
        .title(l10n::calendar_all_day())
        .active(editor.all_day)
        .build();
    all_day.set_sensitive(editor.can_edit_form());
    when_group.add(&all_day);
    let when = When::parse(&editor.start, &editor.end, editor.all_day)
        .or_else(|| When::parse(&editor.start, &editor.start, editor.all_day))
        .map(|when| append_when_rows(&when_group, when, use_24_hour));
    if let Some(rows) = when.clone() {
        all_day.connect_active_notify(move |row| rows.set_all_day(row.is_active()));
    }
    form.append(&when_group);

    let labels = editor
        .choices
        .iter()
        .map(|choice| choice.label.as_str())
        .collect::<Vec<_>>();
    let calendar = gtk::DropDown::from_strings(&labels);
    calendar.set_selected(editor.selected);
    calendar.set_sensitive(editor.can_edit_form());
    calendar.set_valign(gtk::Align::Center);
    calendar.update_property(&[AccessibleProperty::Label(l10n::event_pick_calendar())]);
    let calendar_group = adw::PreferencesGroup::new();
    let calendar_row = adw::ActionRow::builder()
        .title(l10n::event_calendar())
        .build();
    calendar_row.add_suffix(&calendar);
    calendar_row.set_activatable_widget(Some(&calendar));
    calendar_group.add(&calendar_row);
    form.append(&calendar_group);

    Fields {
        title,
        location,
        all_day,
        when,
        calendar,
    }
}

/// The notes, a text area under its heading, tall enough to read as one.
pub(super) fn append_notes(form: &gtk::Box, editor: &EventEditor) -> gtk::TextView {
    let group = adw::PreferencesGroup::builder()
        .title(l10n::event_notes())
        .build();
    let notes = gtk::TextView::new();
    notes.set_wrap_mode(gtk::WrapMode::WordChar);
    notes.set_top_margin(10);
    notes.set_bottom_margin(10);
    notes.set_left_margin(12);
    notes.set_right_margin(12);
    notes.set_size_request(-1, 96);
    notes.buffer().set_text(&editor.notes);
    notes.update_property(&[AccessibleProperty::Label(l10n::event_notes())]);
    let frame = gtk::Frame::new(None);
    frame.add_css_class("view");
    frame.set_child(Some(&notes));
    group.add(&frame);
    form.append(&group);
    notes
}

/// An entry row, named by its title.
fn entry_row(label: &str, value: &str) -> adw::EntryRow {
    adw::EntryRow::builder().title(label).text(value).build()
}
