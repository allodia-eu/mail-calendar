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

    quick_work_draws_held_only_what_it_held();
}

/// A page's controls under `root`, each named `x-{name}`, held as `held` says.
fn controls(root: &gtk::Box, held: &[(&str, bool)]) -> Vec<gtk::Button> {
    while let Some(child) = root.first_child() {
        root.remove(&child);
    }
    held.iter()
        .map(|(name, held)| {
            let button = super::button(name, if *held { HELD } else { FREE }, false, || {});
            button.set_widget_name(&format!("x-{name}"));
            root.append(&button);
            button
        })
        .collect()
}

const HELD: ControlState = ControlState {
    enabled: false,
    running: false,
};

fn quiet(button: &gtk::Button) -> bool {
    button.has_css_class(super::QuietHold::class())
}

/// The held look is decided per control: one that work holds keeps its free look until the work
/// has run longer than the core's threshold; one held before the work began, or when the page
/// was first drawn, is drawn held at once (`docs/waiting.md` rule 8).
fn quick_work_draws_held_only_what_it_held() {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let hold = super::QuietHold::new("x-");
    // Drawn first while work runs: nothing was free before it, so nothing looks free.
    let drawn = controls(&root, &[("save", true), ("refresh", true)]);
    hold.follow(root.upcast_ref(), true);
    assert!(drawn.iter().all(|button| !quiet(button)));
    controls(&root, &[("save", true), ("refresh", false)]);
    hold.follow(root.upcast_ref(), false);

    // Work starts: Refresh, free before it, looks free; Save, held before it, looks held.
    let drawn = controls(&root, &[("save", true), ("refresh", true)]);
    hold.follow(root.upcast_ref(), true);
    let (save, refresh) = (&drawn[0], &drawn[1]);
    assert!(quiet(refresh), "quick work looks free");
    assert!(
        !quiet(save),
        "a control held before the work is drawn held at once"
    );
    assert!(
        !root.has_css_class(super::QuietHold::class()),
        "never the whole page"
    );
    // Drawn again while the work runs, the look follows each control drawn.
    let again = controls(&root, &[("save", true), ("refresh", true)]);
    hold.follow(root.upcast_ref(), true);
    assert!(quiet(&again[1]) && !quiet(&again[0]));

    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now()
        + std::time::Duration::from_millis(
            u64::from(mailcal_bindings::held_look_after_ms()) + 2000,
        );
    while quiet(&again[1]) && std::time::Instant::now() < deadline {
        context.iteration(true);
    }
    assert!(!quiet(&again[1]), "longer work looks held");
    let late = controls(&root, &[("save", true), ("refresh", true)]);
    hold.follow(root.upcast_ref(), true);
    assert!(!quiet(&late[1]), "and stays so while it runs");

    controls(&root, &[("save", true), ("refresh", false)]);
    hold.follow(root.upcast_ref(), false);
    let next = controls(&root, &[("save", true), ("refresh", true)]);
    hold.follow(root.upcast_ref(), true);
    assert!(quiet(&next[1]), "the next work starts quiet again");
    let ended = controls(&root, &[("save", true), ("refresh", false)]);
    hold.follow(root.upcast_ref(), false);
    assert!(ended.iter().all(|button| !quiet(button)));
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
