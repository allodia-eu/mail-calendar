//! The day picker as a person uses it: a press on a day of an open calendar, or Return on it,
//! picks that day, whichever it is; moving between months picks nothing. Asserted on a calendar
//! laid out in a window, through the press the picker follows, and called from the crate's single
//! `gtk::init` test.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::ControlState;

const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};

pub(crate) fn all() {
    with_no_day_a_press_picks_today();
    a_day_in_another_month_is_picked_by_its_own_number();
    the_day_shown_picked_again_sends_nothing();
    moving_between_months_picks_nothing();
    return_picks_the_day_the_calendar_holds();
}

fn settle(ready: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        while context.iteration(false) {}
        if ready() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Runs what is due on the loop: the idle a press leaves behind.
fn drain() {
    while glib::MainContext::default().iteration(false) {}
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

/// A day row for `day`, what it picked, the window it is shown in and its calendar, open and laid
/// out.
fn opened(day: Option<&str>) -> (Rc<RefCell<Vec<Option<String>>>>, gtk::Window, gtk::Calendar) {
    let picked: Rc<RefCell<Vec<Option<String>>>> = Rc::default();
    let told = picked.clone();
    let row = super::day_row("Day", day, "Day", Some("None"), FREE, move |day| {
        told.borrow_mut().push(day);
    });
    let (window, calendar) = open(&row);
    (picked, window, calendar)
}

/// Shows `row` in a window with its calendar laid out, and the calendar.
fn open(row: &adw::ActionRow) -> (gtk::Window, gtk::Calendar) {
    let list = gtk::ListBox::new();
    list.append(row);
    open_in(list.upcast_ref(), row)
}

/// Shows `root` in a window with the calendar of its day row `row` laid out, and the calendar. A
/// popover is not laid out on the test display, so the calendar is shown beside `root` with its
/// controllers, which is all the picker reads.
pub(crate) fn open_in(root: &gtk::Widget, row: &adw::ActionRow) -> (gtk::Window, gtk::Calendar) {
    let calendar = descendants::<gtk::Calendar>(row.upcast_ref())
        .pop()
        .expect("the calendar");
    calendar
        .parent()
        .and_downcast::<gtk::Box>()
        .expect("the popover's content")
        .remove(&calendar);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(root);
    content.append(&calendar);
    let window = gtk::Window::new();
    window.set_child(Some(&content));
    window.present();
    settle(|| calendar.width() > 0);
    assert!(calendar.width() > 0, "the calendar is laid out");
    (window, calendar)
}

/// Presses `target`, inside `calendar`, as the person's press reaches the picker.
fn press(calendar: &gtk::Calendar, target: &gtk::Widget) {
    let middle = gtk::graphene::Point::new(
        f32::from(i16::try_from(target.width() / 2).unwrap_or_default()),
        f32::from(i16::try_from(target.height() / 2).unwrap_or_default()),
    );
    let at = target.compute_point(calendar, &middle).expect("inside");
    let gesture = picker::<gtk::GestureClick>(calendar);
    gesture.emit_by_name::<()>("pressed", &[&1_i32, &f64::from(at.x()), &f64::from(at.y())]);
    drain();
}

/// The picker's own controller on `calendar`.
fn picker<T: IsA<gtk::EventController> + IsA<glib::Object>>(calendar: &gtk::Calendar) -> T {
    let controllers = calendar.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|at| controllers.item(at).and_downcast::<T>())
        .find(|controller| controller.name().as_deref() == Some(super::PICKED))
        .expect("the picker follows the person's act")
}

/// Presses day `number` of the month the calendar shows.
pub(crate) fn press_day(calendar: &gtk::Calendar, number: i32) {
    let label = descendants::<gtk::Label>(calendar.upcast_ref())
        .into_iter()
        .find(|label| {
            label.has_css_class("day-number")
                && !label.has_css_class("other-month")
                && label.text() == number.to_string()
        })
        .expect("the day on the calendar");
    // What the calendar's own press does, which the emitted press does not reach: it selects the
    // day of the month shown.
    let day = glib::DateTime::from_utc(calendar.year(), calendar.month() + 1, number, 0, 0, 0.0)
        .expect("a day");
    calendar.set_date(&day);
    press(calendar, label.upcast_ref());
}

fn with_no_day_a_press_picks_today() {
    let (picked, window, calendar) = opened(None);
    let today = glib::DateTime::now_local().expect("now");
    press_day(&calendar, today.day_of_month());
    let day = today.format("%Y-%m-%d").expect("a day").to_string();
    assert_eq!(
        *picked.borrow(),
        [Some(day)],
        "today, which the calendar already held"
    );
    window.close();
}

fn a_day_in_another_month_is_picked_by_its_own_number() {
    let (picked, window, calendar) = opened(Some("2026-03-15"));
    // The month's arrow keeps the day's number: April 15 is held, and not picked yet.
    let april = glib::DateTime::from_utc(2026, 4, 15, 0, 0, 0.0).expect("a day");
    calendar.set_date(&april);
    drain();
    assert!(picked.borrow().is_empty(), "moving to April picks nothing");
    press_day(&calendar, 15);
    assert_eq!(*picked.borrow(), [Some("2026-04-15".to_owned())]);
    window.close();
}

fn the_day_shown_picked_again_sends_nothing() {
    let (picked, window, calendar) = opened(Some("2026-03-15"));
    press_day(&calendar, 15);
    assert!(picked.borrow().is_empty(), "the day shown changes nothing");
    window.close();
}

fn moving_between_months_picks_nothing() {
    let (picked, window, calendar) = opened(Some("2026-03-15"));
    let arrow = descendants::<gtk::Button>(calendar.upcast_ref())
        .pop()
        .expect("a month's arrow");
    press(&calendar, arrow.upcast_ref());
    assert!(
        picked.borrow().is_empty(),
        "a press beside the days picks nothing"
    );
    window.close();
}

fn return_picks_the_day_the_calendar_holds() {
    let (picked, window, calendar) = opened(None);
    let keys = picker::<gtk::EventControllerKey>(&calendar);
    let _: bool = keys.emit_by_name(
        "key-pressed",
        &[
            &gtk::gdk::Key::Return,
            &0_u32,
            &gtk::gdk::ModifierType::empty(),
        ],
    );
    drain();
    let today = glib::DateTime::now_local().expect("now");
    let day = today.format("%Y-%m-%d").expect("a day").to_string();
    assert_eq!(*picked.borrow(), [Some(day)]);
    window.close();
}
