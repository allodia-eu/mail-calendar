//! The control components, drawn: held and spinning while their work runs, and telling only
//! what the person did.

use std::{cell::Cell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::ControlState;

const RUNNING: ControlState = ControlState {
    enabled: false,
    running: true,
};
const FREE: ControlState = ControlState {
    enabled: true,
    running: false,
};

/// What `widget` asks for across and down, at least and by nature.
fn size(widget: &impl IsA<gtk::Widget>) -> [i32; 4] {
    let (across, across_natural, ..) = widget.measure(gtk::Orientation::Horizontal, -1);
    let (down, down_natural, ..) = widget.measure(gtk::Orientation::Vertical, -1);
    [across, across_natural, down, down_natural]
}

/// The switch component moves when pressed and tells it once, keeps the place of its spinner
/// either way, and the quiet hold keeps a held look away until the core's threshold.
pub(crate) fn a_switch_keeps_its_place_and_quick_work_draws_nothing_held() {
    let told = Rc::new(Cell::new(None));
    let heard = told.clone();
    let idle = super::switch("News", true, FREE, move |on| heard.set(Some(on)));
    let switch = idle
        .last_child()
        .and_downcast::<gtk::Switch>()
        .expect("a switch");
    assert!(switch.is_active() && switch.is_sensitive() && !spins(&idle));
    switch.set_active(false);
    assert_eq!(told.get(), Some(false), "told what it moved to");
    let busy = super::switch("News", false, RUNNING, |_| {});
    assert!(spins(&busy));
    assert_eq!(
        size(&idle),
        size(&busy),
        "the spinner's place is kept either way"
    );

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let quiet = super::QuietHold::default();
    quiet.follow(root.upcast_ref(), true);
    assert!(
        root.has_css_class(super::QuietHold::class()),
        "quick work looks free"
    );
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now()
        + std::time::Duration::from_millis(
            u64::from(mailcal_bindings::held_look_after_ms()) + 2000,
        );
    while root.has_css_class(super::QuietHold::class()) && std::time::Instant::now() < deadline {
        context.iteration(true);
    }
    assert!(
        !root.has_css_class(super::QuietHold::class()),
        "longer work looks held"
    );
    quiet.follow(root.upcast_ref(), true);
    assert!(
        !root.has_css_class(super::QuietHold::class()),
        "and stays so while it runs"
    );
    quiet.follow(root.upcast_ref(), false);
    quiet.follow(root.upcast_ref(), true);
    assert!(
        root.has_css_class(super::QuietHold::class()),
        "the next work starts quiet again"
    );
    quiet.follow(root.upcast_ref(), false);
    assert!(!root.has_css_class(super::QuietHold::class()));
}

pub(crate) fn spins(widget: &impl IsA<gtk::Widget>) -> bool {
    let mut child = widget.as_ref().first_child();
    while let Some(widget) = child {
        if widget.is::<adw::Spinner>() || spins(&widget) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

/// Each control is held and spins while its work runs, is free otherwise, and tells only what
/// the person did.
pub(crate) fn a_control_spins_while_its_work_runs_and_tells_only_what_the_person_did() {
    let told = Rc::new(Cell::new(None));
    let heard = told.clone();
    let row = super::switch_row("Calendar", None, true, RUNNING, move |_, on| {
        heard.set(Some(on));
    });
    assert!(!row.is_sensitive() && spins(&row) && row.is_active());
    assert_eq!(told.get(), None, "drawing it said nothing");
    row.set_active(false);
    assert_eq!(told.get(), Some(false));
    told.set(None);
    row.set_active(true);
    assert_eq!(told.get(), None, "putting it back said nothing");
    let row = super::switch_row("Calendar", Some("note"), false, FREE, move |_, _| {});
    assert!(row.is_sensitive() && !spins(&row));

    let button = super::button("Remove", RUNNING, true, || {});
    assert!(!button.is_sensitive() && spins(&button));
    assert!(button.has_css_class("destructive-action"));
    let button = super::icon_button(super::super::icons::REMOVE, "Remove", RUNNING, || {});
    assert!(!button.is_sensitive() && spins(&button));
    let button = super::icon_button(super::super::icons::REMOVE, "Remove", FREE, || {});
    assert!(button.is_sensitive() && !spins(&button));
    assert_eq!(
        button.icon_name().as_deref(),
        Some(super::super::icons::REMOVE)
    );

    // Running keeps the size the button has idle, so nothing beside it moves.
    let idle = super::button("Turn off", FREE, false, || {});
    let busy = super::button("Turn off", RUNNING, false, || {});
    assert_eq!(size(&idle), size(&busy), "a text button keeps its size");
    let idle = super::icon_button(super::super::icons::REMOVE, "Remove", FREE, || {});
    let busy = super::icon_button(super::super::icons::REMOVE, "Remove", RUNNING, || {});
    assert_eq!(size(&idle), size(&busy), "an icon button keeps its size");

    let picked = Rc::new(Cell::new(None));
    let heard = picked.clone();
    let (row, dropdown) = super::picker_row("Calendar", &["None", "a"], 1, FREE, move |at| {
        heard.set(Some(at));
    });
    assert!(dropdown.is_sensitive() && !spins(&row));
    assert_eq!(picked.get(), None, "drawing it said nothing");
    dropdown.set_selected(0);
    assert_eq!(picked.get(), Some(0));

    let picked = Rc::new(Cell::new(None));
    let heard = picked.clone();
    let row = super::combo_row("New", &["None", "a", "b"], 2, FREE, move |at| {
        heard.set(Some(at));
    });
    assert!(row.is_sensitive() && !spins(&row) && !row.uses_markup());
    assert_eq!(row.selected(), 2);
    assert_eq!(picked.get(), None, "drawing it said nothing");
    row.set_selected(1);
    assert_eq!(picked.get(), Some(1));
    let row = super::combo_row("New", &["None"], 0, RUNNING, |_| {});
    assert!(!row.is_sensitive() && spins(&row));
}

/// A confirmation answers `false` however it goes away without its action.
pub(crate) fn a_confirmation_closed_without_its_action_answers_no() {
    let parent = gtk::Window::new();
    let answer = Rc::new(Cell::new(None));
    let heard = answer.clone();
    let dialog = super::confirm(&parent, "Remove?", "Gone.", "Remove", move |yes| {
        heard.set(Some(yes));
    });
    dialog.close();
    assert_eq!(answer.get(), Some(false));
}
