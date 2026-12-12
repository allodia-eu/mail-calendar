//! The timeline: one drawn strip of consecutive days, scrolling sideways, with a frame across every
//! row for the chosen time. Dragging the frame moves the start and keeps the length; the arrow
//! keys do the same for a keyboard. The strip is Cairo, so each row also gets an accessible node
//! that says what is drawn (`docs/scheduling-assistant.md`, rule 14).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{SchedulingChosen, SchedulingRow, SchedulingSnapshot};

use super::{
    layout::{
        Band, DAY_HEADER, HEADER, Item, Metrics, PIXELS_PER_HOUR, SNAP_MINUTES, arrange, day_width,
        dragged_minutes, frame_span, in_frame, moved_start, opening, reveal, shifted, strip_width,
        total_height, x_of,
    },
    paint::{self, Scene},
    roster::shown_name,
    spoken::{chosen_text, row_text},
};
use crate::{l10n, ui::calendar::grid::hits::semantic_nodes_active};

/// What the timeline draws: the snapshot, and which of its rows are on screen.
struct Data {
    snapshot: Rc<SchedulingSnapshot>,
    listed: Vec<usize>,
    bands: Vec<Band>,
    all_day: bool,
}

#[derive(Default)]
struct State {
    data: Option<Data>,
    /// Where a drag has taken the frame, until it is let go.
    preview: Option<SchedulingChosen>,
    dragging_from: Option<SchedulingChosen>,
    use_24_hour: bool,
}

impl State {
    fn chosen(&self) -> Option<SchedulingChosen> {
        self.preview
            .or_else(|| self.data.as_ref().map(|data| data.snapshot.chosen))
    }
}

/// Where the frame starts after a move: a day column and the minutes in it. Says whether the
/// editor's time changed by it.
pub(super) type Moved = Rc<dyn Fn(i32, u32) -> bool>;

/// Scrolls that wait for the strip to be as wide as they need: first the offset, then showing the
/// chosen time.
#[derive(Clone, Copy, Default)]
struct Pending {
    /// The chosen time and the core's opening minute, while the timeline has not opened yet.
    open: Option<(SchedulingChosen, u32)>,
    offset: Option<f64>,
    reveal: Option<SchedulingChosen>,
}

pub(super) struct Timeline {
    scroll: gtk::ScrolledWindow,
    area: gtk::DrawingArea,
    nodes: gtk::Fixed,
    state: Rc<RefCell<State>>,
    pending: Cell<Pending>,
}

impl Timeline {
    /// `moved` is told where the person put the frame; `scrolled` after the strip scrolled.
    pub(super) fn new(moved: &Moved, scrolled: Rc<dyn Fn()>, use_24_hour: bool) -> Rc<Self> {
        let state = Rc::new(RefCell::new(State {
            use_24_hour,
            ..State::default()
        }));
        let area = gtk::DrawingArea::new();
        area.set_focusable(true);
        area.set_vexpand(false);
        area.update_property(&[AccessibleProperty::Label(l10n::scheduling_title())]);
        let nodes = gtk::Fixed::new();
        nodes.set_can_target(false);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&area));
        overlay.add_overlay(&nodes);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        scroll.set_hexpand(true);
        scroll.set_propagate_natural_height(true);
        scroll.set_child(Some(&overlay));
        // The strip takes focus when its frame is grabbed, and a viewport scrolls to show a focused
        // child: the strip would jump under the pointer as the drag begins.
        if let Some(viewport) = scroll.child().and_downcast::<gtk::Viewport>() {
            viewport.set_scroll_to_focus(false);
        }
        let timeline = Rc::new(Self {
            scroll,
            area,
            nodes,
            state,
            pending: Cell::new(Pending::default()),
        });
        timeline.connect_draw();
        timeline.connect_drag(moved);
        timeline.connect_keys(moved);
        let weak = Rc::downgrade(&timeline);
        timeline
            .scroll
            .hadjustment()
            .connect_value_changed(move |_| {
                if let Some(timeline) = weak.upgrade() {
                    timeline.area.queue_draw();
                }
                scrolled();
            });
        let weak = Rc::downgrade(&timeline);
        timeline.scroll.hadjustment().connect_changed(move |_| {
            if let Some(timeline) = weak.upgrade() {
                timeline.settle();
            }
        });
        let weak = Rc::downgrade(&timeline);
        adw::StyleManager::default().connect_dark_notify(move |_| {
            if let Some(timeline) = weak.upgrade() {
                timeline.area.queue_draw();
            }
        });
        timeline
    }

    pub(super) fn widget(&self) -> &gtk::ScrolledWindow {
        &self.scroll
    }

    fn connect_draw(self: &Rc<Self>) {
        let state = Rc::clone(&self.state);
        let scroll = self.scroll.clone();
        self.area.set_draw_func(move |_, context, width, height| {
            let state = state.borrow();
            let Some(data) = state.data.as_ref() else {
                return;
            };
            let Some(chosen) = state.chosen() else {
                return;
            };
            let rows: Vec<&SchedulingRow> = data
                .listed
                .iter()
                .filter_map(|index| data.snapshot.rows.get(*index))
                .collect();
            let scene = Scene {
                days: &data.snapshot.days,
                rows: &rows,
                chosen,
                bands: &data.bands,
                dark: adw::StyleManager::default().is_dark(),
                use_24_hour: state.use_24_hour,
                offset: scroll.hadjustment().value(),
                pixels_per_hour: PIXELS_PER_HOUR,
            };
            paint::draw(context, &scene, f64::from(width), f64::from(height));
        });
    }

    fn connect_drag(self: &Rc<Self>, moved: &Moved) {
        let drag = gtk::GestureDrag::new();
        drag.set_button(gtk::gdk::BUTTON_PRIMARY);
        let state = Rc::clone(&self.state);
        let area = self.area.clone();
        // No borrow of the state is held across a call into GTK: denying the gesture ends it at
        // once, and its drag-end handler borrows the state again.
        drag.connect_drag_begin(move |gesture, x, y| {
            let grabbed = {
                let mut state = state.borrow_mut();
                let grabbed = state.chosen().is_some_and(|chosen| {
                    y >= DAY_HEADER && in_frame(x, frame_span(chosen, PIXELS_PER_HOUR))
                });
                if grabbed {
                    state.dragging_from = state.chosen();
                }
                grabbed
            };
            if grabbed {
                area.grab_focus();
                area.set_cursor_from_name(Some("grabbing"));
            } else {
                gesture.set_state(gtk::EventSequenceState::Denied);
            }
        });
        let state = Rc::clone(&self.state);
        let area = self.area.clone();
        drag.connect_drag_update(move |_, dx, _| {
            {
                let mut state = state.borrow_mut();
                let Some(from) = state.dragging_from else {
                    return;
                };
                let all_day = state.data.as_ref().is_some_and(|data| data.all_day);
                state.preview = Some(shifted(from, dragged_minutes(dx, PIXELS_PER_HOUR, all_day)));
            }
            area.queue_draw();
        });
        let state = Rc::clone(&self.state);
        let area = self.area.clone();
        let moved = Rc::clone(moved);
        drag.connect_drag_end(move |_, dx, _| {
            let landed = {
                let mut state = state.borrow_mut();
                let Some(from) = state.dragging_from.take() else {
                    return;
                };
                let all_day = state.data.as_ref().is_some_and(|data| data.all_day);
                let minutes = dragged_minutes(dx, PIXELS_PER_HOUR, all_day);
                state.preview = Some(shifted(from, minutes));
                moved_start(from, minutes)
            };
            area.set_cursor_from_name(None);
            // The frame stays where it was put until the next snapshot says so; it goes back only
            // when the time did not change.
            if !moved(landed.0, landed.1) {
                state.borrow_mut().preview = None;
            }
            area.queue_draw();
        });
        self.area.add_controller(drag);

        let motion = gtk::EventControllerMotion::new();
        let state = Rc::clone(&self.state);
        let area = self.area.clone();
        motion.connect_motion(move |_, x, y| {
            let over = {
                let state = state.borrow();
                if state.dragging_from.is_some() {
                    return;
                }
                state.chosen().is_some_and(|chosen| {
                    y >= DAY_HEADER && in_frame(x, frame_span(chosen, PIXELS_PER_HOUR))
                })
            };
            area.set_cursor_from_name(over.then_some("grab"));
        });
        self.area.add_controller(motion);
    }

    /// Left and right move the frame by a step, with Shift by an hour.
    fn connect_keys(self: &Rc<Self>, moved: &Moved) {
        let keys = gtk::EventControllerKey::new();
        let state = Rc::clone(&self.state);
        let area = self.area.clone();
        let moved = Rc::clone(moved);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let direction = match key {
                gtk::gdk::Key::Left => -1,
                gtk::gdk::Key::Right => 1,
                _ => return gtk::glib::Propagation::Proceed,
            };
            // From where the frame is drawn, which a held key has already moved on from the last
            // snapshot.
            let (chosen, all_day) = {
                let state = state.borrow();
                let (Some(chosen), Some(data)) = (state.chosen(), state.data.as_ref()) else {
                    return gtk::glib::Propagation::Proceed;
                };
                (chosen, data.all_day)
            };
            let step = if all_day {
                1440
            } else if modifiers.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
                60
            } else {
                SNAP_MINUTES
            };
            let landed = moved_start(chosen, direction * step);
            state.borrow_mut().preview = Some(shifted(chosen, direction * step));
            area.queue_draw();
            if !moved(landed.0, landed.1) {
                state.borrow_mut().preview = None;
            }
            gtk::glib::Propagation::Stop
        });
        self.area.add_controller(keys);
    }

    /// Draws `snapshot`, listing only `listed` of its rows (the others are on their way out).
    pub(super) fn show(
        &self,
        snapshot: Rc<SchedulingSnapshot>,
        listed: Vec<usize>,
        all_day: bool,
        metrics: Metrics,
    ) {
        let groups: Vec<_> = listed
            .iter()
            .filter_map(|index| snapshot.rows.get(*index))
            .map(|row| row.group)
            .collect();
        let bands = arrange(&groups, metrics);
        let width = strip_width(snapshot.days.len(), PIXELS_PER_HOUR);
        let height = HEADER + total_height(&bands);
        self.area.set_content_width(px(width));
        self.area.set_content_height(px(height));
        let spoken = chosen_text(snapshot.chosen, self.state.borrow().use_24_hour);
        self.area
            .update_property(&[AccessibleProperty::Description(&spoken)]);
        {
            let mut state = self.state.borrow_mut();
            // A snapshot the core just made says where the time is; drawing the same one again
            // leaves a frame the person has moved where it is.
            let fresh = state
                .data
                .as_ref()
                .is_none_or(|data| !Rc::ptr_eq(&data.snapshot, &snapshot));
            if fresh && state.dragging_from.is_none() {
                state.preview = None;
            }
            state.data = Some(Data {
                snapshot,
                listed,
                bands,
                all_day,
            });
        }
        self.rebuild_nodes();
        self.area.queue_draw();
        self.settle();
    }

    /// One node per row for assistive technology, over the strip's visible part.
    fn rebuild_nodes(&self) {
        while let Some(child) = self.nodes.first_child() {
            self.nodes.remove(&child);
        }
        if !semantic_nodes_active() {
            return;
        }
        let state = self.state.borrow();
        let Some(data) = state.data.as_ref() else {
            return;
        };
        let width = strip_width(data.snapshot.days.len(), PIXELS_PER_HOUR);
        for band in &data.bands {
            let Item::Row(position) = band.item else {
                continue;
            };
            let Some(row) = data
                .listed
                .get(position)
                .and_then(|index| data.snapshot.rows.get(*index))
            else {
                continue;
            };
            let spoken = row_text(
                row,
                &data.snapshot.days,
                data.snapshot.chosen,
                state.use_24_hour,
            );
            let node = gtk::Label::new(Some(shown_name(row)));
            node.set_opacity(0.0);
            node.update_property(&[AccessibleProperty::Label(&spoken)]);
            node.set_size_request(px(width), px(band.height));
            self.nodes.put(&node, 0.0, HEADER + band.top);
        }
        // The chosen time is a node of its own, over the frame, so it can be found where it is.
        let chosen = data.snapshot.chosen;
        let (from, to) = frame_span(chosen, PIXELS_PER_HOUR);
        let spoken = chosen_text(chosen, state.use_24_hour);
        let frame = gtk::Label::new(Some(&spoken));
        frame.set_widget_name("scheduling-chosen");
        frame.set_opacity(0.0);
        // Its text may be wider than a short meeting; the node keeps the frame's own width.
        frame.set_ellipsize(gtk::pango::EllipsizeMode::End);
        frame.set_max_width_chars(1);
        frame.update_property(&[AccessibleProperty::Label(&spoken)]);
        frame.set_size_request(px(to - from), px(total_height(&data.bands)));
        self.nodes.put(&frame, from, HEADER);
    }

    /// Scrolls so the chosen time is in view, once the strip is laid out.
    pub(super) fn reveal_chosen(&self, chosen: SchedulingChosen) {
        let mut pending = self.pending.get();
        pending.reveal = Some(chosen);
        self.pending.set(pending);
        self.settle();
    }

    /// Opens on the working day: `opens_at` minutes into the meeting's first day at the left
    /// edge, then further only when the meeting's end would be out of view
    /// (`docs/scheduling-assistant.md`, rule 14).
    pub(super) fn open_at(&self, chosen: SchedulingChosen, opens_at: u32) {
        let mut pending = self.pending.get();
        pending.open = Some((chosen, opens_at));
        self.pending.set(pending);
        self.settle();
    }

    pub(super) fn offset(&self) -> f64 {
        self.scroll.hadjustment().value()
    }

    /// Scrolls to `offset`, once the strip is wide enough to.
    pub(super) fn set_offset(&self, offset: f64) {
        let mut pending = self.pending.get();
        pending.offset = Some(offset);
        self.pending.set(pending);
        self.settle();
    }

    /// A scroll made while the strip is being laid out can leave the viewport where it was; asking
    /// it to place its child again once the layout is done makes it follow the adjustment.
    fn reallocate_later(&self) {
        let viewport = self.scroll.child();
        gtk::glib::idle_add_local_once(move || {
            if let Some(viewport) = viewport {
                viewport.queue_allocate();
            }
        });
    }

    /// Does the waiting scrolls when the strip allows them.
    fn settle(&self) {
        let mut pending = self.pending.get();
        let adjustment = self.scroll.hadjustment();
        let page = adjustment.page_size();
        if page <= 1.0 {
            return;
        }
        let room = adjustment.upper() - page + 1.0;
        if let Some((chosen, opens_at)) = pending.open {
            let opens = x_of(chosen.start_day, f64::from(opens_at), PIXELS_PER_HOUR);
            let at = opening(
                opens,
                frame_span(chosen, PIXELS_PER_HOUR),
                page,
                PIXELS_PER_HOUR,
            );
            if at.max(0.0) > room {
                return;
            }
            adjustment.set_value(at.max(0.0));
            self.reallocate_later();
            pending.open = None;
        }
        if let Some(offset) = pending.offset {
            if offset.max(0.0) > room {
                return;
            }
            adjustment.set_value(offset.max(0.0));
            self.reallocate_later();
            pending.offset = None;
        }
        if let Some(chosen) = pending.reveal {
            match reveal(
                frame_span(chosen, PIXELS_PER_HOUR),
                adjustment.value(),
                page,
                2.0 * PIXELS_PER_HOUR,
            ) {
                Some(target) if target > room => {}
                Some(target) => {
                    adjustment.set_value(target);
                    self.reallocate_later();
                    pending.reveal = None;
                }
                None => pending.reveal = None,
            }
        }
        self.pending.set(pending);
    }

    /// The day columns in view, as fractions of a column from the first shown day.
    pub(super) fn visible_days(&self) -> (f64, f64) {
        let adjustment = self.scroll.hadjustment();
        let whole = day_width(PIXELS_PER_HOUR);
        (
            adjustment.value() / whole,
            (adjustment.value() + adjustment.page_size()) / whole,
        )
    }

    /// Whether the strip has been laid out, so that a scroll position means something.
    pub(super) fn is_laid_out(&self) -> bool {
        self.scroll.hadjustment().page_size() > 1.0
    }
}

fn px(value: f64) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let whole = value.ceil() as i32;
    whole
}
