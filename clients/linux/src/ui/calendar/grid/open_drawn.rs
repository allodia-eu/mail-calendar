//! An event opened as a click on its block would open it, without a click: the peek beside the
//! block, for an open no pointer made (the meeting screenshot's).
//!
//! A peek opened from the model alone has no block to point at, so it points at the middle of the
//! calendar's surfaces, which is their top left corner before they are laid out. This waits for
//! the grid to draw the block instead, scrolls the hours once if the block is not wholly in view,
//! and then hands the block over as a click does (`anchor::set`, then `OpenCalendarEvent`).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;

use super::{
    super::{anchor, model::EventIdentity},
    geometry::Hit,
    scene::GridScene,
    scroll::Framing,
};
use crate::ui::AppInput;

/// What a frame needs to look for the block, and to scroll to it.
pub(super) struct Grid {
    pub(super) drawing: gtk::DrawingArea,
    pub(super) hits: gtk::Fixed,
    pub(super) adjustment: gtk::Adjustment,
    pub(super) scene: Rc<RefCell<GridScene>>,
    pub(super) framing: Rc<Framing>,
    pub(super) sender: relm4::Sender<AppInput>,
}

/// Opens `event`'s peek beside its timed block, on the first frame that shows the block at rest.
pub(super) fn open_when_drawn(grid: Grid, event: EventIdentity) {
    let scrolled = Cell::new(false);
    grid.drawing.clone().add_tick_callback(move |_, _| {
        if step(&grid, &event, &scrolled) {
            gtk::glib::ControlFlow::Break
        } else {
            gtk::glib::ControlFlow::Continue
        }
    });
}

/// One frame's look: whether the event was opened.
///
/// The opening framing goes first, since it would move the hours after the peek had pointed. A
/// block not wholly in view is scrolled to once, and opened on a later frame, when the hours have
/// been laid out where the scroll put them; a block taller than the viewport is opened there too.
fn step(grid: &Grid, event: &EventIdentity, scrolled: &Cell<bool>) -> bool {
    let width = f64::from(grid.drawing.width());
    if grid.framing.is_pending() || width <= 0.0 {
        return false;
    }
    let Some((hit, hour_height)) = block_of(&grid.scene.borrow(), width, event) else {
        return false;
    };
    let (top, bottom) = (
        grid.adjustment.value(),
        grid.adjustment.value() + grid.adjustment.page_size(),
    );
    let in_view = hit.rect.y >= top && hit.rect.y + hit.rect.height <= bottom;
    if !in_view && !scrolled.get() {
        let middle = (hit.rect.y + hit.rect.height / 2.0) * 60.0 / hour_height;
        scrolled.set(grid.framing.seat_at(&grid.adjustment, &grid.scene, middle));
        return false;
    }
    let Some(identity) = hit.identity else {
        return false;
    };
    anchor::set(&grid.hits, anchor::rectangle(&hit.rect));
    grid.sender.emit(AppInput::OpenCalendarEvent(identity));
    true
}

/// The block `event` begins in on the page drawn, and the hour's height it was measured with.
fn block_of(scene: &GridScene, width: f64, event: &EventIdentity) -> Option<(Hit, f64)> {
    if !scene.is_materialized {
        return None;
    }
    scene
        .geometry(width)
        .hits
        .into_iter()
        .find(|hit| {
            hit.identity
                .as_ref()
                .is_some_and(|drawn| drawn.account == event.account && drawn.key == event.key)
        })
        .map(|hit| (hit, scene.hour_height))
}

#[cfg(test)]
#[path = "open_drawn_widget_tests.rs"]
pub(crate) mod widget_tests;
