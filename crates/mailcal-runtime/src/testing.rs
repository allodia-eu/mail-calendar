//! A host that answers by hand, for a core's tests: send an intent, find the question it asked,
//! answer it (or refuse it, fail it, answer it late), and read the snapshots.

use std::{fmt, time::Duration};

use crate::{Asked, Core, Data, Id, Output, Reply, Runtime, Time};

/// A host whose clock and answers the test drives. It starts at time zero and sends a first
/// [`Event::Tick`](crate::Event::Tick), so the core's first needs are asked.
pub struct TestHost<C: Core> {
    runtime: Runtime<C>,
    now: Time,
    open: Vec<Asked<C::Question>>,
    last: Output<C>,
    wake_at: Option<Time>,
}

impl<C: Core> TestHost<C> {
    /// A host around `core`, numbering questions from 1, after its first tick.
    pub fn new(core: C) -> Self {
        Self::with_first_id(core, Id::from_raw(1))
    }

    /// A host around `core`, numbering questions from `first`, after its first tick.
    pub fn with_first_id(core: C, first: Id) -> Self {
        let mut runtime = Runtime::new(core, first);
        let last = runtime.tick(Time::default());
        let mut host = Self {
            runtime,
            now: Time::default(),
            open: Vec::new(),
            last: Output {
                asked: Vec::new(),
                changed: Vec::new(),
                wake_at: None,
                evicted: Vec::new(),
            },
            wake_at: None,
        };
        host.record(last);
        host
    }

    fn record(&mut self, output: Output<C>) -> &Output<C> {
        self.open.extend(output.asked.iter().cloned());
        self.wake_at = output.wake_at;
        self.last = output;
        &self.last
    }

    /// Sends an intent.
    pub fn intent(&mut self, intent: C::Intent) -> &Output<C> {
        let output = self.runtime.intent(self.now, intent);
        self.record(output)
    }

    /// The id of the latest open question that `matches`.
    ///
    /// # Panics
    ///
    /// If no open question matches.
    pub fn asked(&self, matches: impl Fn(&C::Question) -> bool) -> Id {
        self.try_asked(matches)
            .unwrap_or_else(|| panic!("no open question matches; open: {:?}", self.open))
    }

    /// The id of the latest open question that `matches`, if any.
    pub fn try_asked(&self, matches: impl Fn(&C::Question) -> bool) -> Option<Id> {
        self.open
            .iter()
            .rev()
            .find(|asked| matches(&asked.question))
            .map(|asked| asked.id)
    }

    /// Every question asked and not answered yet, oldest first. A question the runtime no
    /// longer awaits stays here until answered: the host cannot tell.
    pub fn open(&self) -> &[Asked<C::Question>] {
        &self.open
    }

    /// Answers a read with `answer`.
    pub fn answer(&mut self, id: Id, answer: C::Answer) -> &Output<C> {
        self.reply(id, Reply::Answer(answer))
    }

    /// Says a write was applied.
    pub fn accept(&mut self, id: Id) -> &Output<C> {
        self.reply(id, Reply::Accepted)
    }

    /// Says a write was refused.
    pub fn refuse(&mut self, id: Id, refusal: C::Refusal) -> &Output<C> {
        self.reply(id, Reply::Refused(refusal))
    }

    /// Says a question failed in transport.
    pub fn fail(&mut self, id: Id, retryable: bool) -> &Output<C> {
        self.reply(id, Reply::Failed { retryable })
    }

    /// Replies to a question.
    pub fn reply(&mut self, id: Id, reply: Reply<C::Answer, C::Refusal>) -> &Output<C> {
        self.open.retain(|asked| asked.id != id);
        let output = self.runtime.answer(self.now, id, reply);
        self.record(output)
    }

    /// Sends a change notice.
    pub fn changed(&mut self, change: C::Change) -> &Output<C> {
        let output = self.runtime.changed(self.now, change);
        self.record(output)
    }

    /// Says the connection came back.
    pub fn reconnected(&mut self) -> &Output<C> {
        let output = self.runtime.reconnected(self.now);
        self.record(output)
    }

    /// Moves the clock on by `by` and ticks.
    pub fn advance(&mut self, by: Duration) -> &Output<C> {
        self.now = self.now.after(by);
        let output = self.runtime.tick(self.now);
        self.record(output)
    }

    /// Moves the clock to the wake-up the runtime asked for, if any and later than now, and
    /// ticks. Returns whether there was one.
    pub fn wake(&mut self) -> bool {
        let Some(at) = self.wake_at else {
            return false;
        };
        self.now = self.now.max(at);
        let output = self.runtime.tick(self.now);
        self.record(output);
        true
    }

    /// Lists evictions in the output without the debug panic, so a test can watch one.
    #[cfg(test)]
    pub(crate) fn quiet(&mut self) {
        self.runtime.quiet();
    }

    /// The host's clock.
    pub fn now(&self) -> Time {
        self.now
    }

    /// The wake-up the runtime asked for last.
    pub fn wake_at(&self) -> Option<Time> {
        self.wake_at
    }

    /// The last event's output.
    pub fn last(&self) -> &Output<C> {
        &self.last
    }

    /// The core.
    pub fn core(&self) -> &C {
        self.runtime.core()
    }

    /// What the runtime holds.
    pub fn data(&self) -> Data<'_, C> {
        self.runtime.data()
    }

    /// The runtime.
    pub fn runtime(&self) -> &Runtime<C> {
        &self.runtime
    }

    /// The snapshot last announced for `surface`.
    ///
    /// # Panics
    ///
    /// If `surface` is not in [`Core::SURFACES`].
    pub fn snapshot(&self, surface: C::Surface) -> &C::Snapshot {
        self.runtime
            .snapshot(surface)
            .unwrap_or_else(|| panic!("{surface:?} is not one of the core's surfaces"))
    }
}

impl<C: Core> fmt::Debug for TestHost<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestHost")
            .field("now", &self.now)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}
