//! What a core reaches during an update ([`Cx`]) and what a snapshot reads ([`Data`]).

use std::{fmt, future::Future, time::Duration};

use crate::{
    Core,
    executor::{Started, TaskId, Tasks},
    reads::{Read, Reads},
    tasks::Io,
    timers::Timers,
    wire::{Asked, Id, NoticeId, Time, bump},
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
        let id = Id::from_raw(bump(&mut self.next));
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
    /// The place the next overlay declared takes in the order.
    overlay_seq: u64,
}

impl<C: Core> Inner<C> {
    pub(crate) fn new(first: Id) -> Self {
        Self {
            now: Time::default(),
            questions: Questions {
                next: first.get(),
                outbox: Vec::new(),
            },
            reads: Reads::new(),
            writes: Writes::new(),
            notices: Notices::new(first.get()),
            tasks: Tasks::new(),
            timers: Timers::new(),
            overlay_seq: 0,
        }
    }

    /// The place of an overlay declared now.
    pub(crate) fn next_overlay(&mut self) -> u64 {
        self.overlay_seq += 1;
        self.overlay_seq
    }
}

/// The core's handle on the runtime during an update: declare writes, start tasks and timers,
/// raise notices, read the data.
pub struct Cx<'a, C: Core> {
    inner: &'a mut Inner<C>,
    /// The task whose update this is.
    task: Option<TaskId>,
}

impl<'a, C: Core> Cx<'a, C> {
    pub(crate) fn new(inner: &'a mut Inner<C>) -> Self {
        Self { inner, task: None }
    }

    pub(crate) fn in_task(inner: &'a mut Inner<C>, task: TaskId) -> Self {
        Self {
            inner,
            task: Some(task),
        }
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
    /// applied: the overlay goes, the affected reads are asked again, and the notice declared
    /// with [`Write::if_failed`] is raised.
    pub fn write(&mut self, question: C::Question, change: C::Change) -> Write<'_, C> {
        let id = self.inner.questions.ask(question);
        let at = self.inner.writes.add(id, change);
        Write::new(self.inner, at, self.task)
    }

    /// Starts a task under `key`, aborting the task the key held. It first runs at the end of
    /// this update; inside it, await only [`Io::ask`] and [`Io::update`]. Declare what the
    /// person sees while it runs on the returned [`Started`].
    pub fn task<F, Fut>(&mut self, key: C::Key, f: F) -> Started<'_, C>
    where
        F: FnOnce(Io<C>) -> Fut,
        Fut: Future<Output = ()> + 'static,
    {
        let id = self.inner.tasks.spawn(key, f);
        Started::new(self.inner, id)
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

    /// The overlays showing, of writes not yet settled and of tasks running, in the order they
    /// were declared. An overlay a write took over from its task keeps the task's place.
    pub fn overlays(&self) -> impl Iterator<Item = &'a C::Overlay> {
        let mut all: Vec<(u64, &'a C::Overlay)> = self
            .inner
            .writes
            .overlays()
            .chain(self.inner.tasks.overlays())
            .collect();
        all.sort_by_key(|(seq, _)| *seq);
        all.into_iter().map(|(_, overlay)| overlay)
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
