//! The controls a page draws from the core's `ControlState` (`docs/waiting.md`): a switch row, a
//! button, a text row, a picker row, a combo row and a confirmation. Each is held while it cannot
//! be used and shows a spinner beside itself while work it started runs, so every page waits the
//! same way.

use adw::prelude::*;
pub(super) use form::{EditorArea, LiveEntry, day_row};
use mailcal_bindings::ControlState;
pub(super) use quiet::QuietHold;
pub(super) use time::{Moment, moment_row};
use unsent::{SENDS_ITSELF, UNSENT};
pub(super) use unsent::{form_unsent, holds_unsent, unsent};

pub(super) use super::confirm::confirm;

#[path = "controls_form.rs"]
pub(super) mod form;
#[path = "controls_quiet.rs"]
mod quiet;
#[path = "controls_refresh.rs"]
pub(super) mod refresh;
#[path = "controls_time.rs"]
pub(super) mod time;
#[path = "controls_unsent.rs"]
mod unsent;

/// A spinner beside a control whose work is running, or nothing.
pub(super) fn spinner(control: ControlState) -> Option<adw::Spinner> {
    control.running.then(|| {
        let spinner = adw::Spinner::new();
        spinner.set_valign(gtk::Align::Center);
        spinner
    })
}

/// An action row titled `title` in plain text: a translated title may hold a bare ampersand.
fn plain_row(title: &str) -> adw::ActionRow {
    let row = super::mailbox::plain_text_row();
    row.set_title(title);
    row
}

/// A switch row. `changed` is told when the person moves it from where it was drawn; putting it
/// back, as a cancelled confirmation does, tells nothing.
pub(super) fn switch_row(
    title: &str,
    subtitle: Option<&str>,
    on: bool,
    control: ControlState,
    changed: impl Fn(&adw::SwitchRow, bool) + 'static,
) -> adw::SwitchRow {
    let row = adw::SwitchRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    if let Some(subtitle) = subtitle {
        row.set_subtitle(subtitle);
    }
    row.set_active(on);
    row.set_sensitive(control.enabled);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    row.connect_active_notify(move |row| {
        if row.is_active() != on {
            changed(row, !on);
        }
    });
    row
}

/// A switch for a row's suffix, named `label` to assistive technology. It moves when pressed and
/// `changed` is told; while the work runs, a spinner beside it, in a place kept for it either way,
/// so nothing beside it moves.
pub(super) fn switch(
    label: &str,
    on: bool,
    control: ControlState,
    changed: impl Fn(bool) + 'static,
) -> gtk::Box {
    let switch = gtk::Switch::new();
    switch.set_active(on);
    switch.set_valign(gtk::Align::Center);
    switch.update_property(&[gtk::accessible::Property::Label(label)]);
    switch.set_sensitive(control.enabled);
    switch.connect_active_notify(move |switch| {
        if switch.is_active() != on {
            changed(switch.is_active());
        }
    });
    let place = gtk::Stack::new();
    place.add_child(&gtk::Box::new(gtk::Orientation::Horizontal, 0));
    if let Some(spinner) = spinner(control) {
        place.add_child(&spinner);
        place.set_visible_child(&spinner);
    }
    place.set_size_request(16, 16);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&place);
    line.append(&switch);
    line
}

/// A button. A destructive one is drawn as the platform draws one. While its work runs, the
/// spinner is drawn over the label, which keeps its place hidden, so the button keeps the size it
/// has idle and nothing beside it moves.
pub(super) fn button(
    label: &str,
    control: ControlState,
    destructive: bool,
    clicked: impl Fn() + 'static,
) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_child(Some(&over(&gtk::Label::new(Some(label)), control)));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    if destructive {
        button.add_css_class("destructive-action");
    }
    button.set_valign(gtk::Align::Center);
    button.set_sensitive(control.enabled);
    button.connect_clicked(move |_| clicked());
    button
}

/// A button drawn as an icon, named by `label` in its tooltip and to assistive technology. While
/// the work it started runs, a spinner the icon's size is drawn in the icon's place, so the button
/// keeps its size.
pub(super) fn icon_button(
    icon: &str,
    label: &str,
    control: ControlState,
    clicked: impl Fn() + 'static,
) -> gtk::Button {
    let button = gtk::Button::new();
    if control.running {
        button.set_child(Some(&over(&gtk::Image::from_icon_name(icon), control)));
        // What setting an icon gives the button by itself, so its padding is the idle one's.
        button.add_css_class("image-button");
    } else {
        button.set_icon_name(icon);
    }
    button.set_tooltip_text(Some(label));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button.set_sensitive(control.enabled);
    button.connect_clicked(move |_| clicked());
    button
}

/// `content` as a button draws it: while `control` runs, hidden but keeping its size, with the
/// spinner over it at the size of an icon.
fn over(content: &impl IsA<gtk::Widget>, control: ControlState) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(content));
    if let Some(spinner) = spinner(control) {
        content.set_opacity(0.0);
        spinner.set_halign(gtk::Align::Center);
        spinner.set_size_request(16, 16);
        overlay.add_overlay(&spinner);
    }
    overlay
}

/// A row that opens something, a question or a form, and starts no work of its own: it is only
/// held, while a change runs on the page, and the spinner is the control's that started it.
pub(super) fn button_row(
    title: &str,
    enabled: bool,
    activated: impl Fn() + 'static,
) -> adw::ButtonRow {
    let row = adw::ButtonRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    row.set_sensitive(enabled);
    row.connect_activated(move |_| activated());
    row
}

/// A row that opens another page and starts no work: held while a change runs on the page.
pub(super) fn nav_row(
    title: &str,
    subtitle: &str,
    enabled: bool,
    activated: impl Fn() + 'static,
) -> adw::ActionRow {
    let row = plain_row(title);
    row.set_subtitle(subtitle);
    row.set_activatable(true);
    row.add_suffix(&gtk::Image::from_icon_name(super::icons::NEXT));
    row.set_sensitive(enabled);
    row.connect_activated(move |_| activated());
    row
}

/// A row that starts work: a button row while it can be pressed, and a row with a spinner before
/// its title while the work it started runs.
pub(super) fn work_row(
    title: &str,
    control: ControlState,
    activated: impl Fn() + 'static,
) -> gtk::Widget {
    match spinner(control) {
        Some(spinner) => {
            let row = plain_row(title);
            row.add_prefix(&spinner);
            row.set_sensitive(control.enabled);
            row.upcast()
        }
        None => button_row(title, control.enabled, activated).upcast(),
    }
}

/// Holds a form's `field` while `control` is held, without a spinner: the spinner is its send
/// button's.
pub(super) fn hold_field(field: &impl IsA<gtk::Widget>, control: ControlState) {
    field.set_sensitive(control.enabled);
}

/// A form's button that sends its fields, in a row whose title says what the fields still leave
/// out. Held while `control` is, or while the fields leave something out ([`FormSend::ready`]);
/// a spinner beside it while the work it started runs.
pub(super) struct FormSend {
    row: adw::ActionRow,
    button: gtk::Button,
    control: ControlState,
}

impl FormSend {
    pub(super) fn new(label: &str, control: ControlState, pressed: impl Fn() + 'static) -> Self {
        let row = plain_row("");
        let button = button(label, control, false, pressed);
        button.add_css_class("suggested-action");
        row.add_suffix(&button);
        Self {
            row,
            button,
            control,
        }
    }

    pub(super) fn row(&self) -> &adw::ActionRow {
        &self.row
    }

    /// Sends the form as its button would, when the button may be pressed: for a field whose
    /// Return sends it.
    pub(super) fn press(&self) {
        if self.button.is_sensitive() {
            self.button.emit_clicked();
        }
    }

    /// The fields as they stand: `missing` says what they leave out, `None` when they can be
    /// sent.
    pub(super) fn ready(&self, missing: Option<&str>) {
        self.row.set_title(missing.unwrap_or_default());
        self.button
            .set_sensitive(self.control.enabled && missing.is_none());
    }
}

/// A row with a text field, which tells `committed` what was typed on Return and when it loses
/// focus, and only when it differs from what it last told, starting from `text`: never on every
/// keystroke, which would store a half-typed value and redraw the page under the cursor, and never
/// twice for one edit, as Return and then the focus leaving would.
pub(super) fn text_row(
    title: &str,
    subtitle: &str,
    text: &str,
    control: ControlState,
    committed: impl Fn(String) + 'static,
) -> adw::ActionRow {
    let row = plain_row(title);
    row.set_subtitle(subtitle);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(title));
    entry.set_text(text);
    entry.set_valign(gtk::Align::Center);
    entry.set_width_chars(24);
    entry.set_sensitive(control.enabled);
    entry.add_css_class(SENDS_ITSELF);
    let sent = std::rc::Rc::new(std::cell::RefCell::new(text.to_owned()));
    let unsent_now = sent.clone();
    entry.connect_changed(move |entry| {
        if entry.text() == unsent_now.borrow().as_str() {
            entry.remove_css_class(UNSENT);
        } else {
            entry.add_css_class(UNSENT);
        }
    });
    let commit = std::rc::Rc::new(move |entry: &gtk::Entry| {
        let typed = entry.text().to_string();
        if typed != *sent.borrow() {
            sent.replace(typed.clone());
            entry.remove_css_class(UNSENT);
            committed(typed);
        }
    });
    let on_activate = commit.clone();
    entry.connect_activate(move |entry| on_activate(entry));
    let focus = gtk::EventControllerFocus::new();
    let left = entry.downgrade();
    focus.connect_leave(move |_| {
        if let Some(entry) = left.upgrade() {
            commit(&entry);
        }
    });
    entry.add_controller(focus);
    row.add_suffix(&entry);
    row
}

/// A full-width text row titled `title`, which tells `committed` what was typed on Return and when
/// it loses focus, once for each edit, as [`text_row`] does: for text longer than a field beside
/// its title can show.
pub(super) fn entry_row(
    title: &str,
    text: &str,
    control: ControlState,
    committed: impl Fn(String) + 'static,
) -> adw::EntryRow {
    let row = adw::EntryRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    row.set_text(text);
    row.set_sensitive(control.enabled);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    row.add_css_class(SENDS_ITSELF);
    let sent = std::rc::Rc::new(std::cell::RefCell::new(text.to_owned()));
    let unsent_now = sent.clone();
    row.connect_changed(move |row| {
        if row.text() == unsent_now.borrow().as_str() {
            row.remove_css_class(UNSENT);
        } else {
            row.add_css_class(UNSENT);
        }
    });
    let commit = std::rc::Rc::new(move |row: &adw::EntryRow| {
        let typed = row.text().to_string();
        if typed != *sent.borrow() {
            sent.replace(typed.clone());
            row.remove_css_class(UNSENT);
            committed(typed);
        }
    });
    let on_activate = commit.clone();
    row.connect_entry_activated(move |row| on_activate(row));
    let focus = gtk::EventControllerFocus::new();
    let left = row.downgrade();
    focus.connect_leave(move |_| {
        if let Some(row) = left.upgrade() {
            commit(&row);
        }
    });
    row.add_controller(focus);
    row
}

/// A button that opens `popover`, held while `control` is. Its arrow gives way to a spinner while
/// the work it started runs, so the button keeps its width.
pub(super) fn menu_button(
    label: &str,
    control: ControlState,
    popover: &gtk::Popover,
) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    let text = gtk::Label::new(Some(label));
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&text);
    match spinner(control) {
        Some(spinner) => content.append(&spinner),
        None => content.append(&gtk::Image::from_icon_name(super::icons::SHOW_DETAILS)),
    }
    button.set_child(Some(&content));
    button.set_popover(Some(popover));
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.set_sensitive(control.enabled);
    button
}

/// A check that `toggled` is told about when the person moves it from where it was drawn.
pub(super) fn check(
    label: &str,
    active: bool,
    control: ControlState,
    toggled: impl Fn(bool) + 'static,
) -> gtk::CheckButton {
    let check = gtk::CheckButton::with_label(label);
    check.set_active(active);
    check.set_sensitive(control.enabled);
    if let Some(text) = check.child().and_downcast::<gtk::Label>() {
        text.set_wrap(true);
        text.set_xalign(0.0);
    }
    check.connect_toggled(move |check| {
        if check.is_active() != active {
            toggled(check.is_active());
        }
    });
    check
}

/// A row that picks one of `labels`. `picked` is told the position the person picked, and never
/// the one it was drawn with.
pub(super) fn picker_row(
    title: &str,
    labels: &[&str],
    selected: u32,
    control: ControlState,
    picked: impl Fn(u32) + 'static,
) -> (adw::ActionRow, gtk::DropDown) {
    let row = plain_row(title);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    let dropdown = gtk::DropDown::from_strings(labels);
    dropdown.set_selected(selected);
    dropdown.set_valign(gtk::Align::Center);
    dropdown.set_sensitive(control.enabled);
    dropdown.connect_selected_notify(move |dropdown| picked(dropdown.selected()));
    row.add_suffix(&dropdown);
    (row, dropdown)
}

/// A combo row titled `title` that picks one of `labels`, for a picker that must be named by its
/// title: a row holding a `GtkDropDown` is named by the selected item, which a relation makes win
/// over an explicit label. `picked` is told the position the person picked, and never the one it
/// was drawn with.
pub(super) fn combo_row(
    title: &str,
    labels: &[&str],
    selected: u32,
    control: ControlState,
    picked: impl Fn(u32) + 'static,
) -> adw::ComboRow {
    let row = adw::ComboRow::new();
    row.set_use_markup(false);
    row.set_title(title);
    row.set_model(Some(&gtk::StringList::new(labels)));
    row.set_selected(selected);
    row.set_sensitive(control.enabled);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    row.connect_selected_notify(move |row| picked(row.selected()));
    row
}

/// A row that picks one of a few `labels` as a linked box of toggle buttons, the GNOME idiom for
/// one choice among a few (what `AdwToggleGroup` draws). `picked` is told the position the person
/// picked, and never the one it was drawn with.
pub(super) fn choice_row(
    title: &str,
    labels: &[&str],
    selected: usize,
    control: ControlState,
    picked: impl Fn(usize) + 'static,
) -> adw::ActionRow {
    let row = plain_row(title);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    let choices = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    choices.add_css_class("linked");
    choices.set_valign(gtk::Align::Center);
    choices.set_sensitive(control.enabled);
    let picked = std::rc::Rc::new(picked);
    let mut first: Option<gtk::ToggleButton> = None;
    for (position, label) in labels.iter().enumerate() {
        let button = gtk::ToggleButton::with_label(label);
        // One group, so picking one releases the others, and the keyboard treats them as one
        // choice rather than unrelated switches.
        match &first {
            Some(anchor) => button.set_group(Some(anchor)),
            None => first = Some(button.clone()),
        }
        button.set_active(position == selected);
        let picked = picked.clone();
        button.connect_toggled(move |button| {
            // Releasing one raises another, so only the press that selects is told.
            if button.is_active() && position != selected {
                picked(position);
            }
        });
        choices.append(&button);
    }
    row.add_suffix(&choices);
    row
}

#[cfg(test)]
#[path = "controls_tests.rs"]
pub(crate) mod tests;
