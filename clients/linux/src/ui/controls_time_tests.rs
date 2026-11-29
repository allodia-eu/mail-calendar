//! The time picker: `HH:MM` read and written on the 24-hour clock whatever the person's clock,
//! and what a spin of the hour, the minute or AM and PM tells. The widget half is called from the
//! crate's single `gtk::init` test.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;

use super::{crosses_noon, hhmm, hour_of, minutes_of, shown_hour, time_button};

#[test]
fn a_time_is_read_only_as_hh_mm() {
    assert_eq!(minutes_of("00:00"), Some(0));
    assert_eq!(minutes_of("09:05"), Some(9 * 60 + 5));
    assert_eq!(minutes_of("23:59"), Some(23 * 60 + 59));
    for refused in ["24:00", "12:60", "noon", "", "9"] {
        assert_eq!(minutes_of(refused), None, "{refused:?}");
    }
    assert_eq!(hhmm(9 * 60 + 5), "09:05");
    assert_eq!(hhmm(0), "00:00");
}

/// Every hour of the day survives the spin buttons on either clock.
#[test]
fn every_hour_round_trips_on_both_clocks() {
    for hour in 0..24 {
        for use_24_hour in [true, false] {
            let (shown, afternoon) = shown_hour(hour, use_24_hour);
            assert_eq!(
                hour_of(shown, afternoon, use_24_hour),
                hour,
                "{hour} {use_24_hour}"
            );
        }
    }
    assert_eq!(shown_hour(0, false), (12, false), "midnight is 12 AM");
    assert_eq!(shown_hour(12, false), (12, true), "noon is 12 PM");
    assert_eq!(shown_hour(17, false), (5, true));
    assert_eq!(shown_hour(17, true), (17, true));
}

#[test]
fn only_eleven_to_twelve_and_back_crosses_noon() {
    assert!(crosses_noon(11, 12) && crosses_noon(12, 11));
    for (before, after) in [(12, 1), (1, 12), (10, 11), (5, 6)] {
        assert!(!crosses_noon(before, after), "{before} to {after}");
    }
}

pub(crate) fn all() {
    a_spin_tells_each_new_time_on_the_24_hour_clock();
    spinning_the_hour_across_twelve_turns_am_and_pm();
}

/// The hour spin button of `button`'s picker, and what it told.
fn hours_of(time: &str) -> (gtk::MenuButton, gtk::SpinButton, Rc<RefCell<Vec<String>>>) {
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let telling = told.clone();
    let button = time_button("Start time", time, false, move |time| {
        telling.borrow_mut().push(time);
    });
    let popover = button.popover().expect("the picker");
    let hours = descendants::<gtk::SpinButton>(popover.upcast_ref())
        .into_iter()
        .next()
        .expect("the hour");
    (button, hours, told)
}

fn spinning_the_hour_across_twelve_turns_am_and_pm() {
    let (button, hours, told) = hours_of("11:30");
    hours.set_value(12.0);
    assert_eq!(
        button.label().as_deref(),
        Some("12:30 PM"),
        "11 AM up is noon"
    );
    hours.set_value(11.0);
    assert_eq!(button.label().as_deref(), Some("11:30 AM"), "and back down");
    hours.set_value(1.0);
    hours.set_value(12.0);
    assert_eq!(
        *told.borrow(),
        ["12:30", "11:30", "01:30", "00:30"],
        "12 to 1 keeps AM"
    );

    let (button, hours, told) = hours_of("23:00");
    hours.set_value(12.0);
    assert_eq!(
        button.label().as_deref(),
        Some("12:00 AM"),
        "11 PM up is midnight"
    );
    assert_eq!(*told.borrow(), ["00:00"], "told once, on the 24-hour clock");
}

fn descendants<T: IsA<gtk::Widget>>(root: &gtk::Widget) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(wanted) = widget.downcast_ref::<T>() {
            found.push(wanted.clone());
        }
        found.extend(descendants::<T>(&widget));
        child = widget.next_sibling();
    }
    found
}

fn a_spin_tells_each_new_time_on_the_24_hour_clock() {
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    let telling = told.clone();
    let button = time_button("Start time", "09:30", false, move |time| {
        telling.borrow_mut().push(time);
    });
    assert_eq!(button.label().as_deref(), Some("9:30 AM"));
    let popover = button.popover().expect("the picker");
    let spins = descendants::<gtk::SpinButton>(popover.upcast_ref());
    let [hours, minutes] = spins.as_slice() else {
        panic!("an hour and a minute");
    };
    assert_eq!((hours.value_as_int(), minutes.value_as_int()), (9, 30));
    hours.set_value(10.0);
    hours.set_value(9.0);
    minutes.set_value(45.0);
    let later = descendants::<gtk::ToggleButton>(popover.upcast_ref())
        .into_iter()
        .find(|toggle| toggle.label().as_deref() == Some("PM"))
        .expect("PM");
    later.set_active(true);
    assert_eq!(
        *told.borrow(),
        ["10:30", "09:30", "09:45", "21:45"],
        "back to the time drawn is told too: the core holds the one told last"
    );
    assert_eq!(
        button.label().as_deref(),
        Some("9:45 PM"),
        "the button follows"
    );

    let quiet: Rc<RefCell<Vec<String>>> = Rc::default();
    let noting = quiet.clone();
    let button = time_button("End time", "17:00", true, move |time| {
        noting.borrow_mut().push(time);
    });
    assert_eq!(button.label().as_deref(), Some("17:00"));
    let popover = button.popover().expect("the picker");
    assert!(
        descendants::<gtk::ToggleButton>(popover.upcast_ref()).is_empty(),
        "no AM or PM on a 24-hour clock"
    );
    let spins = descendants::<gtk::SpinButton>(popover.upcast_ref());
    spins[0].set_value(23.0);
    spins[0].set_value(0.0);
    assert_eq!(*quiet.borrow(), ["23:00", "00:00"]);
}
