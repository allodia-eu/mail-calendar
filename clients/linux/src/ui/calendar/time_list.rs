//! A time picked from a list, as Outlook's start and end dropdowns offer it: the core's choices, an
//! end's each with how long the event would last.

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::EventTimeChoice;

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

/// A button showing the entry at `current`, whose popover lists `entries`; `picked` hears the
/// index of the one chosen.
pub(super) fn time_list_button(
    name: &str,
    entries: &[TimeEntry],
    current: Option<usize>,
    picked: impl Fn(usize) + 'static,
) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.set_valign(gtk::Align::Center);
    button.set_always_show_arrow(true);
    button.update_property(&[AccessibleProperty::Label(name)]);
    if let Some(entry) = current.and_then(|index| entries.get(index)) {
        button.set_label(&entry.time);
    }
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
