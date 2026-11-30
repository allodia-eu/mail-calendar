//! Timing one reading-open, step by step.
//!
//! Split from `reading.rs`, which holds the open itself: this is the instrumentation that answers
//! "which `await` is a slow one sitting in". The same question about a folder switch, which the
//! core only owns the middle of, is [`SwitchMarks`].

use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

/// Rising id for one reading-open, so two overlapping opens can be told apart in the log and a
/// retried one stays recognisable across its attempts.
static OPEN_SEQ: AtomicU64 = AtomicU64::new(0);

/// Times a reading-open step by step, at `debug`.
///
/// The reading view sits on its spinner until the open publishes, and every step
/// between is an `await`: a store read, the accounts lock, a provider round-trip, the inline-image
/// and attachment reads. When an open does not come back, "which one of those is it in" is the only
/// question worth asking, and one elapsed figure for the whole open cannot answer it.
///
/// Durations, byte counts and a synthetic id only: no key, no address, no subject
/// (`docs/logging.md`).
pub(crate) struct OpenTrace {
    id: u64,
    started: Instant,
    pub(crate) lap: Instant,
}

impl OpenTrace {
    pub(crate) fn new() -> Self {
        let now = Instant::now();
        Self {
            id: OPEN_SEQ.fetch_add(1, Ordering::Relaxed),
            started: now,
            lap: now,
        }
    }

    /// Logs how long the step just finished took, and starts the next lap.
    pub(crate) fn step(&mut self, what: &str) {
        log::debug!(
            "read[{}]: {what} in {}ms",
            self.id,
            self.lap.elapsed().as_millis()
        );
        self.lap = Instant::now();
    }

    /// Logs an outcome against the whole open rather than the current lap.
    pub(crate) fn total(&self, what: &str) {
        log::debug!(
            "read[{}]: {what} after {}ms",
            self.id,
            self.started.elapsed().as_millis()
        );
    }
}

/// When the core handled a folder or account switch: the three instants a host cannot see.
///
/// A host that times a switch from the click to the painted list owns both ends; the middle is
/// the core's, and it is the only part that can say how long the intent waited for a runtime
/// thread, how long it ran before the rebuild began, and when the rebuilt list went out. Instants
/// of one process, so the host subtracts them from its own.
#[derive(Clone, Copy, Debug, Default)]
pub struct SwitchMarks {
    /// `App::dispatch` began handling the select intent.
    pub entered: Option<Instant>,
    /// The first rebuild after that began.
    pub rebuild_started: Option<Instant>,
    /// That rebuild's snapshot was handed to the observer.
    pub published: Option<Instant>,
}

impl SwitchMarks {
    fn entered_now() -> Self {
        Self {
            entered: Some(Instant::now()),
            ..Self::default()
        }
    }

    /// Only the first rebuild after the switch counts: a later one belongs to a sync.
    fn note_rebuild_started(&mut self) {
        if self.entered.is_some() && self.rebuild_started.is_none() {
            self.rebuild_started = Some(Instant::now());
        }
    }

    /// Only the first publish after the switch's rebuild began counts.
    fn note_published(&mut self) {
        if self.rebuild_started.is_some() && self.published.is_none() {
            self.published = Some(Instant::now());
        }
    }
}

static SWITCH: Mutex<SwitchMarks> = Mutex::new(SwitchMarks {
    entered: None,
    rebuild_started: None,
    published: None,
});

fn marks_locked() -> std::sync::MutexGuard<'static, SwitchMarks> {
    SWITCH.lock().expect("switch marks mutex poisoned")
}

/// Starts a new switch, forgetting the last one's marks.
pub(crate) fn switch_entered() {
    *marks_locked() = SwitchMarks::entered_now();
}

/// A rebuild began.
pub(crate) fn switch_rebuild_started() {
    marks_locked().note_rebuild_started();
}

/// A rebuild is about to publish.
pub(crate) fn switch_published() {
    marks_locked().note_published();
}

/// The marks of the latest switch, for a host that logs where its time went.
#[must_use]
pub fn switch_marks() -> SwitchMarks {
    *marks_locked()
}

#[cfg(test)]
mod switch_tests {
    use super::SwitchMarks;

    #[test]
    fn a_switch_keeps_its_first_rebuild_and_first_publish_only() {
        let mut marks = SwitchMarks::entered_now();
        marks.note_published();
        assert!(
            marks.published.is_none(),
            "no publish before a rebuild began"
        );

        marks.note_rebuild_started();
        let started = marks.rebuild_started;
        marks.note_rebuild_started();
        marks.note_published();
        let published = marks.published;
        marks.note_published();

        assert_eq!(marks.rebuild_started, started);
        assert_eq!(marks.published, published);
        assert!(marks.entered <= marks.rebuild_started);
        assert!(marks.rebuild_started <= marks.published);
    }

    #[test]
    fn a_rebuild_with_no_switch_before_it_is_not_counted() {
        let mut marks = SwitchMarks::default();
        marks.note_rebuild_started();
        assert!(marks.rebuild_started.is_none());
    }
}
