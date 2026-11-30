//! Where a folder switch spends its time, from the click to the painted list.
//!
//! The core logs how long a rebuild took, and a rebuild is a small part of what a switch costs:
//! the click is queued behind the main loop, the intent crosses to a runtime thread, the
//! snapshot crosses back (through the observer's debounce) and is drawn by every pane, and the
//! toolkit lays the new rows out and paints them in a frame of its own. Each hand-off is a place
//! for a delay, so each one is stamped and the switch is reported as **one** `debug` line when
//! its frame has been painted:
//!
//! ```text
//! folder switch: click>dispatch 0.4ms, >core 0.2ms, >rebuild 0.1ms, rebuild 6.0ms, publish>ui 0.3ms,
//!   update 1.2ms, render 14.0ms (header 1.0, folders 0.1, list 9.0, toolbar 1.0, reading 2.0,
//!   rest 0.9; click render 12.0ms), >paint 11.0ms, total 33.3ms, snapshots 1, renders 2
//! ```
//!
//! Read left to right: the click handler to the intent leaving the host; the intent waiting for a
//! runtime thread; the core's work before it rebuilds; the rebuild; the publish arriving on the
//! main loop (a debounce shows here); pulling the snapshot into the model; every pane drawing it;
//! the frame clock painting. `click render` is the shell's redraw that the click's own input
//! message causes, before any snapshot has arrived: a full redraw of the old list. Durations
//! only: no key, no address, no subject (`docs/logging.md`).

use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

use adw::prelude::*;
use mailcal_bindings::SwitchMarks;

use super::folder_pane::SidebarTarget;

/// The parts of the shell's redraw that are timed separately.
#[derive(Clone, Copy)]
pub(super) enum Pane {
    Header,
    Folders,
    List,
    Toolbar,
    Reading,
    Rest,
}

const PANES: usize = 6;

#[derive(Default)]
struct Trace {
    armed: bool,
    clicked: Option<Instant>,
    dispatched: Option<Instant>,
    received: Option<Instant>,
    /// When the latest signal's update began.
    update_started: Option<Instant>,
    rendered: Option<Instant>,
    update: Duration,
    /// Per pane, over the redraws after the snapshot arrived.
    laps: [Duration; PANES],
    /// The redraws before it: the click's own.
    click_render: Duration,
    snapshots: u32,
    renders: u32,
    painting: Option<(gtk::gdk::FrameClock, gtk::glib::SignalHandlerId)>,
}

thread_local! {
    static TRACE: RefCell<Trace> = RefCell::new(Trace::default());
}

fn with(change: impl FnOnce(&mut Trace)) {
    TRACE.with(|trace| change(&mut trace.borrow_mut()));
}

/// A sidebar row that switches the list was activated: starts timing a switch.
pub(super) fn click(target: &SidebarTarget) {
    if matches!(target, SidebarTarget::UnifiedGroup) || !log::log_enabled!(log::Level::Debug) {
        return;
    }
    arm();
}

/// Starts timing a switch from now, forgetting the last one.
fn arm() {
    with(|trace| {
        if let Some((clock, id)) = trace.painting.take() {
            clock.disconnect(id);
        }
        *trace = Trace {
            armed: true,
            clicked: Some(Instant::now()),
            ..Trace::default()
        };
    });
}

/// The click's intent has been handed to the core.
pub(super) fn dispatched() {
    with(|trace| {
        if trace.armed && trace.dispatched.is_none() {
            trace.dispatched = Some(Instant::now());
        }
    });
}

/// A mailbox-list signal reached the main loop, before the host pulls it.
pub(super) fn received() {
    with(|trace| {
        if trace.armed && trace.rendered.is_none() {
            trace.snapshots += 1;
            let now = Instant::now();
            trace.received.get_or_insert(now);
            trace.update_started = Some(now);
        }
    });
}

/// The host has pulled the snapshot and run what follows it.
pub(super) fn updated() {
    with(|trace| {
        if let (true, Some(began), None) =
            (trace.armed, trace.update_started.take(), trace.rendered)
        {
            trace.update += began.elapsed();
        }
    });
}

/// Times the sections of one shell redraw: call [`Laps::end`] as each one finishes.
pub(super) struct Laps {
    last: Instant,
}

impl Laps {
    pub(super) fn start() -> Self {
        Self {
            last: Instant::now(),
        }
    }

    pub(super) fn end(&mut self, pane: Pane) {
        let now = Instant::now();
        let took = now.saturating_duration_since(self.last);
        self.last = now;
        with(|trace| {
            if trace.armed && trace.rendered.is_none() && trace.received.is_some() {
                trace.laps[pane as usize] += took;
            } else if trace.armed && trace.rendered.is_none() {
                trace.click_render += took;
            }
        });
    }
}

/// A shell redraw finished. Once a snapshot has been drawn, waits for the frame that paints it.
pub(super) fn rendered(window: &adw::ApplicationWindow) {
    with(|trace| {
        if !trace.armed || trace.rendered.is_some() {
            return;
        }
        trace.renders += 1;
        if trace.received.is_none() {
            return;
        }
        trace.rendered = Some(Instant::now());
        let Some(clock) = window.frame_clock() else {
            trace.armed = false;
            return;
        };
        let id = clock.connect_after_paint(|_| painted());
        clock.request_phase(gtk::gdk::FrameClockPhase::PAINT);
        trace.painting = Some((clock, id));
    });
}

fn painted() {
    let line = TRACE.with(|trace| {
        let mut trace = trace.borrow_mut();
        if !trace.armed || trace.rendered.is_none() {
            return None;
        }
        trace.armed = false;
        if let Some((held, id)) = trace.painting.take() {
            held.disconnect(id);
        }
        Some(trace.report(mailcal_bindings::switch_marks(), Instant::now()))
    });
    if let Some(line) = line {
        log::debug!("{line}");
    }
}

fn ms(duration: Duration) -> String {
    format!("{:.1}", duration.as_secs_f64() * 1000.0)
}

/// `to - from` as milliseconds, or `?` when either end was not stamped for this switch.
fn between(from: Option<Instant>, to: Option<Instant>) -> String {
    match (from, to) {
        (Some(from), Some(to)) if to >= from => format!("{}ms", ms(to - from)),
        _ => "?".to_owned(),
    }
}

impl Trace {
    /// The report, once the frame was painted at `painted`. `marks` are the core's stamps.
    fn report(&self, marks: SwitchMarks, painted: Instant) -> String {
        // The core's marks of an earlier switch, or of a sync's rebuild, are not this click's.
        let after_click = |mark: Option<Instant>| mark.filter(|at| Some(*at) >= self.clicked);
        let entered = after_click(marks.entered);
        let started = after_click(marks.rebuild_started);
        let published = after_click(marks.published);
        let [header, folders, list, toolbar, reading, rest] = self.laps.map(ms);
        format!(
            "folder switch: click>dispatch {}, >core {}, >rebuild {}, rebuild {}, \
             publish>ui {}, update {}ms, render {}ms (header {header}, folders {folders}, \
             list {list}, toolbar {toolbar}, reading {reading}, rest {rest}; click render {}ms), \
             >paint {}, total {}, snapshots {}, renders {}",
            between(self.clicked, self.dispatched),
            between(self.dispatched, entered),
            between(entered, started),
            between(started, published),
            between(published, self.received),
            ms(self.update),
            ms(self.laps.iter().sum()),
            ms(self.click_render),
            between(self.rendered, Some(painted)),
            between(self.clicked, Some(painted)),
            self.snapshots,
            self.renders,
        )
    }
}

/// Whether a switch is being timed, for the test that watches one finish.
#[cfg(test)]
fn armed() -> bool {
    TRACE.with(|trace| trace.borrow().armed)
}

#[cfg(test)]
#[path = "switch_trace_tests.rs"]
pub(crate) mod tests;
