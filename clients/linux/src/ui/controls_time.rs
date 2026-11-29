//! A moment a form holds: a day and a time on the person's clock, in one row. GTK has no time
//! picker, so the time is a button that opens hour and minute spin buttons, with AM and PM beside
//! them on a 12-hour clock, as GNOME Calendar picks a time. The core speaks `HH:MM` on the 24-hour
//! clock both ways; only the button and the spin buttons follow the person's clock.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::ControlState;

use super::{form::day_button, plain_row, spinner};
use crate::{
    l10n,
    ui::calendar::date::{full_clock, meridiem},
};

/// What a moment row shows and how its two buttons are named.
pub(in crate::ui) struct Moment<'a> {
    pub(in crate::ui) title: &'a str,
    /// The day, `YYYY-MM-DD`, or `None` for none.
    pub(in crate::ui) day: Option<&'a str>,
    /// What the day button says: the day, or what no day means.
    pub(in crate::ui) day_label: &'a str,
    /// The day button's name to assistive technology.
    pub(in crate::ui) day_name: &'a str,
    /// Labels the button under the calendar that picks no day, where none may be picked.
    pub(in crate::ui) none: Option<&'a str>,
    /// `HH:MM`, drawn only beside a day.
    pub(in crate::ui) time: Option<&'a str>,
    /// The time button's name to assistive technology.
    pub(in crate::ui) time_name: &'a str,
    pub(in crate::ui) use_24_hour: bool,
}

/// A row titled with the moment, its day button and, beside a day, its time button, held while
/// `control` is. `day` is told the day picked (or `None`), `time` each time the person sets
/// (`HH:MM`); neither is told the value it was drawn with.
pub(in crate::ui) fn moment_row(
    moment: &Moment<'_>,
    control: ControlState,
    day: impl Fn(Option<String>) + 'static,
    time: impl Fn(String) + 'static,
) -> adw::ActionRow {
    let row = plain_row(moment.title);
    if let Some(spinner) = spinner(control) {
        row.add_suffix(&spinner);
    }
    let day_picker = day_button(
        moment.day_name,
        moment.day,
        moment.day_label,
        moment.none,
        day,
    );
    row.add_suffix(&day_picker);
    if let Some(drawn) = moment.time.filter(|_| moment.day.is_some()) {
        row.add_suffix(&time_button(
            moment.time_name,
            drawn,
            moment.use_24_hour,
            time,
        ));
    }
    // The row is held, not only its buttons, so the whole row draws held.
    row.set_sensitive(control.enabled);
    row.set_activatable_widget(Some(&day_picker));
    row
}

/// A button saying `time` on the person's clock, named `name`, that opens spin buttons for the
/// hour and the minute. `picked` is told each new time the person sets, as `HH:MM`, and never the
/// one it last told, starting from `time`.
pub(in crate::ui) fn time_button(
    name: &str,
    time: &str,
    use_24_hour: bool,
    picked: impl Fn(String) + 'static,
) -> gtk::MenuButton {
    let minutes = minutes_of(time).unwrap_or(0);
    let button = gtk::MenuButton::new();
    button.set_valign(gtk::Align::Center);
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    show(&button, &full_clock(minutes, use_24_hour));
    let (hour, afternoon) = shown_hour(minutes / 60, use_24_hour);
    let hours = if use_24_hour {
        spin(0, 23, hour, l10n::time_picker_hours())
    } else {
        spin(1, 12, hour, l10n::time_picker_hours())
    };
    let minute = spin(0, 59, minutes % 60, l10n::time_picker_minutes());
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&hours);
    content.append(&gtk::Label::new(Some(":")));
    content.append(&minute);
    let period = (!use_24_hour).then(|| {
        let morning = gtk::ToggleButton::with_label(meridiem(false));
        let later = gtk::ToggleButton::with_label(meridiem(true));
        later.set_group(Some(&morning));
        if afternoon {
            later.set_active(true);
        } else {
            morning.set_active(true);
        }
        let both = gtk::Box::new(gtk::Orientation::Vertical, 0);
        both.add_css_class("linked");
        both.set_valign(gtk::Align::Center);
        both.append(&morning);
        both.append(&later);
        content.append(&both);
        (morning, later)
    });
    let popover = gtk::Popover::new();
    popover.set_child(Some(&content));
    button.set_popover(Some(&popover));

    // Weak throughout: the button owns the popover and every spin button these handlers sit on.
    let told = Rc::new(RefCell::new(hhmm(minutes)));
    let (weak_button, weak_hours, weak_minute) =
        (button.downgrade(), hours.downgrade(), minute.downgrade());
    let weak_period = period.as_ref().map(|(_, later)| later.downgrade());
    let changed = Rc::new(move || {
        let (Some(button), Some(hours), Some(minute)) = (
            weak_button.upgrade(),
            weak_hours.upgrade(),
            weak_minute.upgrade(),
        ) else {
            return;
        };
        let afternoon = weak_period
            .as_ref()
            .and_then(glib::WeakRef::upgrade)
            .is_some_and(|later| later.is_active());
        let set = whole(hours.value_as_int());
        let at = hour_of(set, afternoon, use_24_hour) * 60 + whole(minute.value_as_int());
        show(&button, &full_clock(at, use_24_hour));
        let value = hhmm(at);
        if *told.borrow() != value {
            told.replace(value.clone());
            picked(value);
        }
    });
    let before = std::cell::Cell::new(hour);
    let crossing = changed.clone();
    let flip = period
        .as_ref()
        .map(|(morning, later)| (morning.downgrade(), later.downgrade()));
    hours.connect_value_changed(move |hours| {
        let now = whole(hours.value_as_int());
        // Toggled first, which tells the time with the new hour; the hour's own tell then finds
        // nothing new.
        // The other one of the pair is pressed: one of a group is never let go by itself.
        if crosses_noon(before.replace(now), now)
            && let Some((morning, later)) = flip.as_ref()
            && let (Some(morning), Some(later)) = (morning.upgrade(), later.upgrade())
        {
            if later.is_active() {
                morning.set_active(true);
            } else {
                later.set_active(true);
            }
        }
        crossing();
    });
    let minute_changed = changed.clone();
    minute.connect_value_changed(move |_| minute_changed());
    if let Some((_, later)) = &period {
        later.connect_toggled(move |_| changed());
    }
    button
}

/// Shows `said` on the time button, and describes the button by it: its name says what it sets,
/// and would otherwise hide the time to a screen reader.
fn show(button: &gtk::MenuButton, said: &str) {
    button.set_label(said);
    button.update_property(&[gtk::accessible::Property::Description(said)]);
}

/// Whether a 12-hour clock's hour moved across noon or midnight, from 11 to 12 or back: AM and PM
/// change with it.
fn crosses_noon(before: u32, after: u32) -> bool {
    matches!((before, after), (11, 12) | (12, 11))
}

/// A wrapping spin button from `low` to `high`, showing `value` in two digits, named `name`.
fn spin(low: u32, high: u32, value: u32, name: &str) -> gtk::SpinButton {
    let spin = gtk::SpinButton::with_range(f64::from(low), f64::from(high), 1.0);
    spin.set_orientation(gtk::Orientation::Vertical);
    spin.set_wrap(true);
    spin.set_numeric(true);
    spin.set_value(f64::from(value));
    spin.update_property(&[gtk::accessible::Property::Label(name)]);
    spin.connect_output(|spin| {
        spin.set_text(&format!("{:02}", spin.value_as_int()));
        glib::Propagation::Stop
    });
    spin
}

fn whole(value: i32) -> u32 {
    u32::try_from(value).unwrap_or_default()
}

/// The minutes past midnight of `HH:MM`, or `None` for anything else.
fn minutes_of(time: &str) -> Option<u32> {
    let (hours, minutes) = time.split_once(':')?;
    let (hours, minutes) = (hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// `HH:MM` on the 24-hour clock, as the core takes a time.
fn hhmm(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// The hour the spin button shows for `hour` (0 to 23), and whether it is after noon.
fn shown_hour(hour: u32, use_24_hour: bool) -> (u32, bool) {
    if use_24_hour {
        return (hour, hour >= 12);
    }
    let shown = match hour % 12 {
        0 => 12,
        other => other,
    };
    (shown, hour >= 12)
}

/// The hour (0 to 23) the spin button's `shown` hour means.
fn hour_of(shown: u32, afternoon: bool, use_24_hour: bool) -> u32 {
    if use_24_hour {
        return shown % 24;
    }
    shown % 12 + if afternoon { 12 } else { 0 }
}

#[cfg(test)]
#[path = "controls_time_tests.rs"]
pub(crate) mod tests;
