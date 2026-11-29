//! The controls of a form the core holds, where every edit is sent as it is made so what depends on
//! it (the form's Save, its refusal) follows as the person types: a day picker, a one-line text
//! row and a text area. Each is held while its `ControlState` is, and the record's text is put
//! back in a field only where it differs, without being sent again.

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::ControlState;

use super::spinner;

/// A row naming a day, which opens a calendar to pick another. Where the day may be left empty,
/// `none` labels a button under the calendar that picks no day. `picked` is told the day the
/// person picked (`YYYY-MM-DD`), or `None` for none, and never the day it was drawn with.
pub(in crate::ui) fn day_row(
    title: &str,
    day: Option<&str>,
    label: &str,
    none: Option<&str>,
    control: ControlState,
    picked: impl Fn(Option<String>) + 'static,
) -> adw::ActionRow {
    let row = super::plain_row(title);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    let calendar = gtk::Calendar::new();
    if let Some(date) = day.and_then(date_of) {
        calendar.set_date(&date);
    }
    let popover = gtk::Popover::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&calendar);
    popover.set_child(Some(&content));
    let button = gtk::MenuButton::new();
    button.set_label(label);
    button.set_popover(Some(&popover));
    button.set_valign(gtk::Align::Center);
    button.update_property(&[gtk::accessible::Property::Label(title)]);
    // The row is held, not only its button, so the whole row draws held.
    row.set_sensitive(control.enabled);
    let picked = std::rc::Rc::new(picked);
    let (drawn, shut, pick) = (day.map(str::to_owned), popover.clone(), picked.clone());
    calendar.connect_day_selected(move |calendar| {
        let chosen = calendar.date().format("%Y-%m-%d").map(String::from);
        if let Ok(chosen) = chosen
            && drawn.as_deref() != Some(chosen.as_str())
        {
            shut.popdown();
            pick(Some(chosen));
        }
    });
    if let Some(none) = none.filter(|_| day.is_some()) {
        let clear = gtk::Button::with_label(none);
        clear.add_css_class("flat");
        let shut = popover.clone();
        clear.connect_clicked(move |_| {
            shut.popdown();
            picked(None);
        });
        content.append(&clear);
    }
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    row
}

/// A `YYYY-MM-DD` day as the calendar takes it.
fn date_of(day: &str) -> Option<glib::DateTime> {
    let mut parts = day.splitn(3, '-').map(str::parse::<i32>);
    let (year, month, date) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    glib::DateTime::from_utc(year, month, date, 0, 0, 0.0).ok()
}

/// A full-width text row that tells its `changed` what it holds on every edit the person makes.
pub(in crate::ui) struct LiveEntry {
    row: adw::EntryRow,
    handler: glib::SignalHandlerId,
}

impl LiveEntry {
    pub(in crate::ui) fn new(
        title: &str,
        text: &str,
        control: ControlState,
        changed: impl Fn(String) + 'static,
    ) -> Self {
        let row = adw::EntryRow::new();
        row.set_use_markup(false);
        row.set_title(title);
        row.set_text(text);
        row.set_sensitive(control.enabled);
        if let Some(spinner) = spinner(control) {
            row.add_suffix(&spinner);
        }
        let handler = row.connect_changed(move |row| changed(row.text().to_string()));
        Self { row, handler }
    }

    pub(in crate::ui) fn row(&self) -> &adw::EntryRow {
        &self.row
    }

    /// Puts `text` in the row where it holds something else, without telling.
    pub(in crate::ui) fn show(&self, text: &str) {
        if self.row.text() != text {
            self.row.block_signal(&self.handler);
            self.row.set_text(text);
            self.row.unblock_signal(&self.handler);
        }
    }
}

/// A text area of a few lines, named `label`, that tells its `changed` what it holds on every
/// edit the person makes.
pub(in crate::ui) struct LiveText {
    area: gtk::Box,
    view: gtk::TextView,
    handler: glib::SignalHandlerId,
}

impl LiveText {
    pub(in crate::ui) fn new(
        label: &str,
        text: &str,
        control: ControlState,
        changed: impl Fn(String) + 'static,
    ) -> Self {
        let view = gtk::TextView::new();
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_accepts_tab(false);
        for set in [
            gtk::TextView::set_top_margin,
            gtk::TextView::set_bottom_margin,
            gtk::TextView::set_left_margin,
            gtk::TextView::set_right_margin,
        ] {
            set(&view, 12);
        }
        view.update_property(&[gtk::accessible::Property::Label(label)]);
        view.buffer().set_text(text);
        view.set_sensitive(control.enabled);
        let handler = view.buffer().connect_changed(move |buffer| {
            let (start, end) = buffer.bounds();
            changed(buffer.text(&start, &end, false).to_string());
        });
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_min_content_height(160);
        scroll.set_child(Some(&view));
        let frame = gtk::Frame::new(None);
        frame.add_css_class("view");
        frame.set_child(Some(&scroll));
        frame.set_hexpand(true);
        let area = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        area.append(&frame);
        if let Some(spinner) = spinner(control) {
            area.append(&spinner);
        }
        Self {
            area,
            view,
            handler,
        }
    }

    pub(in crate::ui) fn area(&self) -> &gtk::Box {
        &self.area
    }

    pub(in crate::ui) fn view(&self) -> &gtk::TextView {
        &self.view
    }

    /// What the area holds.
    pub(in crate::ui) fn text(&self) -> String {
        let buffer = self.view.buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, false).to_string()
    }

    /// Puts `text` in the area where it holds something else, without telling.
    pub(in crate::ui) fn show(&self, text: &str) {
        if self.text() != text {
            let buffer = self.view.buffer();
            buffer.block_signal(&self.handler);
            buffer.set_text(text);
            buffer.unblock_signal(&self.handler);
        }
    }
}
