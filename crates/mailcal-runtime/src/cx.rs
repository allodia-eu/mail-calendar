//! What a core reaches during an update ([`Cx`]) and what a snapshot reads ([`Data`]).

use std::{fmt, future::Future, time::Duration};

use crate::{
    Core,
    reads::{Read, Reads},
    tasks::{Io, Tasks},
    timers::Timers,
    wire::{Asked, Id, NoticeId, Time},
    writes::{Notices, Write, Writes},
};

/// The questions for the host, numbered. Ids only rise and are never reused.
pub(crate) struct Questions<Q> {
    next: u64,
    outbox: Vec<Asked<Q>>,
}

impl<Q> Questions<Q> {
    /// Queues `question` under a new id.
    pub(crate) fn ask(&mut self, question: Q) -> Id {
        let id = Id::from_raw(self.next);
        self.next += 1;
        self.outbox.push(Asked { id, question });
        id
    }

    /// The id the next question will carry.
    pub(crate) fn next_id(&self) -> Id {
        Id::from_raw(self.next)
    }

    /// The questions queued since the last take, in the order asked.
    pub(crate) fn take(&mut self) -> Vec<Asked<Q>> {
        std::mem::take(&mut self.outbox)
    }
}

/// The runtime's state beside the core.
pub(crate) struct Inner<C: Core> {
    pub(crate) now: Time,
    pub(crate) questions: Questions<C::Question>,
    pub(crate) reads: Reads<C>,
    pub(crate) writes: Writes<C>,
    pub(crate) notices: Notices<C::Notice>,
    pub(crate) tasks: Tasks<C>,
    pub(crate) timers: Timers<C>,
}

impl<C: Core> Inner<C> {
    pub(crate) fn new() -> Self {
        Self {
            now: Time::default(),
            questions: Questions {
                next: 1,
                outbox: Vec::new(),
            },
            reads: Reads::new(),
            writes: Writes::new(),
            notices: Notices::new(),
            tasks: Tasks::new(),
            timers: Timers::new(),
        }
    }
}

/// The core's handle on the runtime during an update: declare writes, start tasks and timers,
/// raise notices, read the data.
pub struct Cx<'a, C: Core> {
    inner: &'a mut Inner<C>,
}

impl<'a, C: Core> Cx<'a, C> {
    pub(crate) fn new(inner: &'a mut Inner<C>) -> Self {
        Self { inner }
    }

    /// The time of the event being handled.
    pub fn now(&self) -> Time {
        self.inner.now
    }

    /// What the runtime holds: the needed reads, the overlays, the notices.
    pub fn data(&self) -> Data<'_, C> {
        Data { inner: self.inner }
    }

    /// Asks `question`, a write that changes what `change` describes. Declare what the person
    /// sees meanwhile and what a refusal says on the returned [`Write`].
    ///
    /// On acceptance every read `change` affects is asked again, and the overlay goes once each
    /// of them holds an answer asked after the acceptance. On a refusal the overlay goes at once
    /// and the notice is raised. If the write fails in transport, nobody knows whether it was
    /// applied: the overlay goes and the affected reads are asked again.
    pub fn write(&mut self, question: C::Question, change: C::Change) -> Write<'_, C> {
        let id = self.inner.questions.ask(question);
        Write::new(self.inner.writes.add(id, change))
    }

    /// Starts a task under `key`, aborting the task the key held. It first runs at the end of
    /// this update; inside it, await only [`Io::ask`] and [`Io::update`].
    pub fn task<F, Fut>(&mut self, key: C::Key, f: F)
    where
        F: FnOnce(Io<C>) -> Fut,
        Fut: Future<Output = ()> + 'static,
    {
        self.inner.tasks.spawn(key, f);
    }

    /// Aborts the task under `key`: its questions' answers never land and it is never resumed.
    pub fn abort(&mut self, key: &C::Key) {
        self.inner.tasks.abort(key);
    }

    /// Runs `f` once `delay` has passed, replacing the timer `key` held.
    pub fn after(
        &mut self,
        key: C::Key,
        delay: Duration,
        f: impl for<'b> FnOnce(&mut C, &mut Cx<'b, C>) + 'static,
    ) {
        let at = self.inner.now.after(delay);
        self.inner.timers.set(key, at, Box::new(f));
    }

    /// Cancels the timer under `key`.
    pub fn cancel(&mut self, key: &C::Key) {
        self.inner.timers.cancel(key);
    }

    /// Raises a notice.
    pub fn notify(&mut self, notice: C::Notice) -> NoticeId {
        self.inner.notices.raise(notice)
    }

    /// Dismisses a notice. An unknown id is ignored.
    pub fn dismiss(&mut self, id: NoticeId) {
        self.inner.notices.dismiss(id);
    }
}

impl<C: Core> fmt::Debug for Cx<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cx")
            .field("now", &self.inner.now)
            .finish_non_exhaustive()
    }
}

/// What the runtime holds, as a snapshot reads it.
pub struct Data<'a, C: Core> {
    inner: &'a Inner<C>,
}

impl<'a, C: Core> Data<'a, C> {
    pub(crate) fn new(inner: &'a Inner<C>) -> Self {
        Self { inner }
    }

    /// The time of the event being handled.
    pub fn now(&self) -> Time {
        self.inner.now
    }

    /// The read of `query`, if it is needed.
    pub fn read(&self, query: &C::Query) -> Option<Read<'a, C::Answer>> {
        self.inner.reads.read(query)
    }

    /// The overlays of the writes not yet settled, oldest first.
    pub fn overlays(&self) -> impl Iterator<Item = &'a C::Overlay> {
        self.inner.writes.overlays()
    }

    /// The notices raised and not dismissed, oldest first.
    pub fn notices(&self) -> impl Iterator<Item = (NoticeId, &'a C::Notice)> {
        self.inner.notices.iter()
    }
}

impl<C: Core> fmt::Debug for Data<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Data")
            .field("now", &self.inner.now)
            .field("reads", &self.inner.reads.len())
            .field("writes", &self.inner.writes.len())
            .finish_non_exhaustive()
    }
}
