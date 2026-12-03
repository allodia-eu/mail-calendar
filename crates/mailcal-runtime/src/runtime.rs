//! The runtime: one event in, the questions, changed surfaces and next wake-up out.

use std::fmt;

use crate::{
    Core, Cx, Data, Needs,
    cx::Inner,
    tasks,
    wire::{Answered, Asked, Id, Reply, Time},
    writes::Verdict,
};

/// Everything that can happen to a core.
pub enum Event<C: Core> {
    /// Time passed; nothing else happened. A host sends it at the `wake_at` it was given.
    Tick,
    /// The person asked for something.
    Intent(C::Intent),
    /// The host answered a question.
    Answer(Answered<C::Answer, C::Refusal>),
    /// The server says something changed: the reads it affects are asked again, and an answer
    /// to a question asked before the notice is dropped.
    Changed(C::Change),
    /// The host's connection to the server came back, and it may have missed change notices:
    /// every need is asked again.
    Reconnected,
}

impl<C: Core> fmt::Debug for Event<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tick => f.write_str("Tick"),
            Self::Intent(_) => f.write_str("Intent"),
            Self::Answer(answered) => f.debug_tuple("Answer").field(&answered.id).finish(),
            Self::Changed(_) => f.write_str("Changed"),
            Self::Reconnected => f.write_str("Reconnected"),
        }
    }
}

/// What one event produced.
pub struct Output<C: Core> {
    /// The questions to ask, in one batch.
    pub asked: Vec<Asked<C::Question>>,
    /// The surfaces whose snapshots changed; pull each with [`Runtime::snapshot`].
    pub changed: Vec<C::Surface>,
    /// When to send the next [`Event::Tick`], replacing any earlier wake-up. A time at or before
    /// the event's own means at once.
    pub wake_at: Option<Time>,
}

impl<C: Core> fmt::Debug for Output<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Output")
            .field("asked", &self.asked)
            .field("changed", &self.changed)
            .field("wake_at", &self.wake_at)
            .finish()
    }
}

/// A core with its runtime. Feed it events; it hands back what to ask and what to redraw.
pub struct Runtime<C: Core> {
    core: C,
    inner: Inner<C>,
    /// The last snapshot announced per surface, in [`Core::SURFACES`] order.
    shown: Vec<Option<C::Snapshot>>,
}

impl<C: Core> Runtime<C> {
    /// A runtime around `core`. Nothing is asked until the first event; send [`Event::Tick`] to
    /// start.
    pub fn new(core: C) -> Self {
        Self {
            core,
            inner: Inner::new(),
            shown: C::SURFACES.iter().map(|_| None).collect(),
        }
    }

    /// The core.
    pub fn core(&self) -> &C {
        &self.core
    }

    /// What the runtime holds: the needed reads, the overlays, the notices.
    pub fn data(&self) -> Data<'_, C> {
        Data::new(&self.inner)
    }

    /// The last snapshot announced for `surface`; `None` before the first event.
    pub fn snapshot(&self, surface: C::Surface) -> Option<&C::Snapshot> {
        let at = C::SURFACES.iter().position(|s| *s == surface)?;
        self.shown[at].as_ref()
    }

    /// Handles one event at `now`. Time never runs backwards: an earlier `now` counts as the
    /// last one.
    ///
    /// In order: due timers fire, the event is applied, ready tasks run, the needs are
    /// reconciled (new, changed and due reads asked, unneeded ones dropped), settled overlays
    /// retire, and every surface's snapshot is derived and compared with the last one announced.
    pub fn handle(&mut self, now: Time, event: Event<C>) -> Output<C> {
        let inner = &mut self.inner;
        inner.now = inner.now.max(now);
        let mark = inner.timers.mark();
        while let Some(fire) = inner.timers.pop_due(inner.now, mark) {
            fire(&mut self.core, &mut Cx::new(inner));
            tasks::run(&mut self.core, inner);
        }
        match event {
            Event::Tick => {}
            Event::Intent(intent) => self.core.intent(&mut Cx::new(inner), intent),
            Event::Answer(Answered { id, reply }) => answer(inner, id, reply),
            Event::Changed(change) => inner.reads.changed(&change),
            Event::Reconnected => inner.reads.reconnected(),
        }
        tasks::run(&mut self.core, inner);

        let mut needs = Needs::new();
        self.core.needs(&mut needs);
        let now = inner.now;
        inner
            .reads
            .reconcile(needs.into_queries(), now, |q| inner.questions.ask(q));
        inner.writes.retire(&inner.reads);

        let mut changed = Vec::new();
        for (surface, shown) in C::SURFACES.iter().zip(&mut self.shown) {
            let snapshot = self.core.snapshot(*surface, &Data::new(inner));
            if shown.as_ref() != Some(&snapshot) {
                *shown = Some(snapshot);
                changed.push(*surface);
            }
        }
        let wake_at = match (inner.timers.next(), inner.reads.next_retry()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        Output {
            asked: inner.questions.take(),
            changed,
            wake_at,
        }
    }

    /// [`Event::Tick`] at `now`.
    pub fn tick(&mut self, now: Time) -> Output<C> {
        self.handle(now, Event::Tick)
    }

    /// [`Event::Intent`] at `now`.
    pub fn intent(&mut self, now: Time, intent: C::Intent) -> Output<C> {
        self.handle(now, Event::Intent(intent))
    }

    /// [`Event::Answer`] at `now`. An answer to a question nobody awaits any more is ignored.
    pub fn answer(&mut self, now: Time, id: Id, reply: Reply<C::Answer, C::Refusal>) -> Output<C> {
        self.handle(now, Event::Answer(Answered { id, reply }))
    }

    /// [`Event::Changed`] at `now`.
    pub fn changed(&mut self, now: Time, change: C::Change) -> Output<C> {
        self.handle(now, Event::Changed(change))
    }

    /// [`Event::Reconnected`] at `now`.
    pub fn reconnected(&mut self, now: Time) -> Output<C> {
        self.handle(now, Event::Reconnected)
    }

    /// How many requests the runtime still awaits: reads, then tasks' questions; and how many
    /// tasks are live.
    #[cfg(test)]
    pub(crate) fn awaiting(&self) -> (usize, usize, usize) {
        let inner = &self.inner;
        (
            inner.reads.asking(),
            inner.tasks.pending(),
            inner.tasks.len(),
        )
    }
}

/// Routes a reply to the read, task or write that asked it; any other is ignored.
fn answer<C: Core>(inner: &mut Inner<C>, id: Id, reply: Reply<C::Answer, C::Refusal>) {
    let now = inner.now;
    if inner.reads.owns(id) {
        inner.reads.answer(id, reply, now);
    } else if inner.tasks.owns(id) {
        inner.tasks.answer(id, reply);
    } else {
        let next = inner.questions.next_id();
        match inner.writes.answer(id, reply, next, &mut inner.reads) {
            Verdict::Refused(Some(notice)) => {
                inner.notices.raise(notice);
            }
            Verdict::Unknown | Verdict::Accepted | Verdict::Refused(None) | Verdict::Failed => {}
        }
    }
}

impl<C: Core> fmt::Debug for Runtime<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Runtime")
            .field("now", &self.inner.now)
            .field("reads", &self.inner.reads.len())
            .field("writes", &self.inner.writes.len())
            .field("tasks", &self.inner.tasks.len())
            .field("timers", &self.inner.timers.len())
            .finish_non_exhaustive()
    }
}
