//! A time typed or picked from a list, as Outlook's start and end fields offer it: the core's
//! choices, an end's each with how long the event would last, and any time typed, which the core
//! reads (`event_time_parse`).

use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{EventTimeChoice, event_time_parse};

use super::date::clock;
use crate::l10n;

/// The list's height: about eight entries, with the picked one scrolled into view.
const LIST_HEIGHT: i32 = 280;

/// One entry as the list draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TimeEntry {
    pub(super) time: String,
    pub(super) duration: Option<String>,
}

impl TimeEntry {
    pub(super) fn new(choice: &EventTimeChoice, use_24_hour: bool) -> Self {
        Self {
            time: clock(choice.minutes, use_24_hour),
            duration: choice.duration_minutes.map(duration),
        }
    }

    fn label(&self) -> String {
        self.duration.as_ref().map_or_else(
            || self.time.clone(),
            |duration| format!("{} ({duration})", self.time),
        )
    }
}

/// How long an event lasts, as an end's entry says it: "30 min", "1 h", "2 h 30 min".
pub(super) fn duration(minutes: u32) -> String {
    let (hours, rest) = (i64::from(minutes / 60), i64::from(minutes % 60));
    match (hours, rest) {
        (0, rest) => l10n::event_duration_minutes(rest),
        (hours, 0) => l10n::event_duration_hours(hours),
        (hours, rest) => l10n::event_duration_hours_minutes(&hours.to_string(), &rest.to_string()),
    }
}

/// A field showing `shown`, the time as it stands, that takes a time typed into it, beside an
/// arrow whose popover lists `entries`. `picked` hears the index of an entry chosen, `typed` the
/// minutes a typed time names. A typed text that names no time is marked on Return and put back
/// when the field is left. `id` names the field for the test agent.
pub(super) fn time_field(
    id: &str,
    name: &str,
    shown: &str,
    list: (&[TimeEntry], Option<usize>),
    picked: impl Fn(usize) + 'static,
    typed: impl Fn(u32) + 'static,
) -> gtk::Box {
    let entry = gtk::Entry::new();
    entry.set_text(shown);
    entry.set_width_chars(6);
    entry.set_max_width_chars(8);
    entry.set_valign(gtk::Align::Center);
    entry.set_widget_name(id);
    entry.update_property(&[AccessibleProperty::Label(name)]);
    let typed = Rc::new(typed);
    let shown = Rc::new(shown.to_owned());
    // `leaving` puts back a text that names no time, rather than marking it.
    let commit = {
        let (typed, shown) = (Rc::clone(&typed), Rc::clone(&shown));
        move |entry: &gtk::Entry, leaving: bool| {
            let text = entry.text();
            if text.as_str() == shown.as_str() {
                return;
            }
            match event_time_parse(text.to_string()) {
                Some(minutes) => {
                    // After this signal: the change draws the field again.
                    let typed = Rc::clone(&typed);
                    gtk::glib::idle_add_local_once(move || typed(minutes));
                }
                None if leaving => {
                    entry.set_text(&shown);
                    entry.remove_css_class("error");
                }
                None => entry.add_css_class("error"),
            }
        }
    };
    let on_return = commit.clone();
    entry.connect_activate(move |entry| on_return(entry, false));
    let focus = gtk::EventControllerFocus::new();
    let left = entry.clone();
    focus.connect_leave(move |_| commit(&left, true));
    entry.add_controller(focus);

    let button = time_list_button(name, list.0, list.1, picked);
    let field = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    field.add_css_class("linked");
    field.set_valign(gtk::Align::Center);
    field.append(&entry);
    field.append(&button);
    field
}

/// The arrow whose popover lists `entries`, `current` selected; `picked` hears the index of the
/// one chosen.
fn time_list_button(
    name: &str,
    entries: &[TimeEntry],
    current: Option<usize>,
    picked: impl Fn(usize) + 'static,
) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.set_valign(gtk::Align::Center);
    button.set_always_show_arrow(true);
    button.update_property(&[AccessibleProperty::Label(&l10n::event_time_choices(name))]);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.add_css_class("navigation-sidebar");
    for entry in entries {
        let label = gtk::Label::new(Some(&entry.label()));
        label.set_xalign(0.0);
        list.append(&label);
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(LIST_HEIGHT);
    scroll.set_max_content_height(LIST_HEIGHT);
    scroll.set_propagate_natural_width(true);
    scroll.set_child(Some(&list));
    let popover = gtk::Popover::new();
    popover.set_child(Some(&scroll));
    button.set_popover(Some(&popover));
    let shown = list.clone();
    popover.connect_map(move |_| {
        let row = current.and_then(|index| shown.row_at_index(i32::try_from(index).ok()?));
        if let Some(row) = row {
            shown.select_row(Some(&row));
            row.grab_focus();
        }
    });
    let closing = popover.clone();
    let picked = std::rc::Rc::new(picked);
    list.connect_row_activated(move |_, row| {
        closing.popdown();
        // After the popover has gone: the change draws this button again.
        if let Ok(index) = usize::try_from(row.index()) {
            let picked = std::rc::Rc::clone(&picked);
            gtk::glib::idle_add_local_once(move || picked(index));
        }
    });
    button
}

#[cfg(test)]
mod tests {
    use super::duration;

    #[test]
    fn a_length_is_said_in_hours_and_minutes() {
        assert_eq!(duration(30), "30 min");
        assert_eq!(duration(60), "1 h");
        assert_eq!(duration(150), "2 h 30 min");
    }
}
