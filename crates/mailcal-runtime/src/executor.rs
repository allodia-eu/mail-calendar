//! The executor of keyed tasks. Its interface to the rest of the runtime is [`Tasks::spawn`],
//! [`Tasks::abort`], [`Tasks::owns`], [`Tasks::answer`] and [`run`]; it reaches the rest only
//! through `Inner::questions` and [`Cx`].
//!
//! A task is polled only inside an event: when it starts, and when a reply or an update result
//! wakes it. A task that waits with nothing the runtime holds able to wake it (a future from
//! another crate, a combinator that drops wakers), that wakes itself more than [`MAX_IDLE`] times
//! without progress, or that runs more than [`MAX_UPDATES`] updates in one event, is evicted:
//! listed in the event's output, and a panic in a debug build.

use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    fmt,
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Wake, Waker},
};

use crate::{
    Core, Cx,
    cx::Inner,
    tasks::{Answer, Io, Shared},
    wire::Id,
    writes::Outcome,
};

/// The polls in a row one task may take within one event that neither run an update nor ask a
/// question.
pub(crate) const MAX_IDLE: usize = 1_000;

/// The updates one task may run within one event. A loop over a long list stays far below it;
/// a loop that never ends does not.
pub(crate) const MAX_UPDATES: usize = 100_000;

/// Set when something wakes the task. `Arc` and atomics because [`Wake`] needs them; the runtime
/// itself stays on one thread.
#[derive(Default)]
struct Flag(AtomicBool);

impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskId(u64);

struct Task<C: Core> {
    key: C::Key,
    id: TaskId,
    /// Out while the executor polls it.
    future: Option<Pin<Box<dyn Future<Output = ()>>>>,
    shared: Rc<RefCell<Shared<C>>>,
    woken: Arc<Flag>,
    /// What the person sees while it runs, each with its place in the declaration order, until
    /// a write of its own takes it over.
    overlays: Vec<(u64, C::Overlay)>,
}

/// The live tasks, the questions they await, and which are ready to be polled.
pub(crate) struct Tasks<C: Core> {
    next: u64,
    live: Vec<Task<C>>,
    /// Questions asked by live tasks: the id, the task and the await's token. Nothing else.
    pending: BTreeMap<Id, (TaskId, u64)>,
    ready: VecDeque<TaskId>,
    /// The keys of the tasks evicted during the current event.
    pub(crate) evicted: Vec<C::Key>,
    /// Lets a test watch an eviction without the debug panic.
    #[cfg(test)]
    pub(crate) quiet: bool,
}

impl<C: Core> Tasks<C> {
    pub(crate) fn new() -> Self {
        Self {
            next: 0,
            live: Vec::new(),
            pending: BTreeMap::new(),
            ready: VecDeque::new(),
            evicted: Vec::new(),
            #[cfg(test)]
            quiet: false,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.live.len()
    }

    #[cfg(test)]
    pub(crate) fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Starts a task under `key`, aborting the one it replaces. It first runs at the end of the
    /// event.
    pub(crate) fn spawn<F, Fut>(&mut self, key: C::Key, f: F) -> TaskId
    where
        F: FnOnce(Io<C>) -> Fut,
        Fut: Future<Output = ()> + 'static,
    {
        self.abort(&key);
        self.next += 1;
        let id = TaskId(self.next);
        let shared = Rc::new(RefCell::new(Shared::new()));
        let future = f(Io::new(Rc::clone(&shared)));
        self.live.push(Task {
            key,
            id,
            future: Some(Box::pin(future)),
            shared,
            woken: Arc::default(),
            overlays: Vec::new(),
        });
        self.ready.push_back(id);
        id
    }

    /// The overlays of the live tasks, each with its place in the declaration order.
    pub(crate) fn overlays(&self) -> impl Iterator<Item = (u64, &C::Overlay)> {
        self.live
            .iter()
            .flat_map(|t| t.overlays.iter().map(|(seq, overlay)| (*seq, overlay)))
    }

    /// Takes the overlay of task `id` equal to `overlay`, for a write of its own; returns its
    /// place in the order.
    pub(crate) fn take_overlay(&mut self, id: TaskId, overlay: &C::Overlay) -> Option<u64> {
        let task = self.get(id)?;
        let at = task.overlays.iter().position(|(_, o)| o == overlay)?;
        Some(task.overlays.remove(at).0)
    }

    /// Resolves the await `token` of task `id` on a write with `outcome`.
    pub(crate) fn settle(&mut self, id: TaskId, token: u64, outcome: Outcome) {
        if let Some(live) = self.get(id) {
            let mut shared = live.shared.borrow_mut();
            shared.waiting.retain(|t| *t != token);
            shared.outcomes.push((token, outcome));
            let waker = shared.waker(token);
            drop(shared);
            if let Some(waker) = waker {
                waker.wake();
            }
            self.ready.push_back(id);
        }
    }

    /// Ends the task under `key`: it is never resumed, and its questions leave the registry, so
    /// their answers are ignored.
    pub(crate) fn abort(&mut self, key: &C::Key) {
        if let Some(at) = self.live.iter().position(|t| t.key == *key) {
            let id = self.live.remove(at).id;
            self.pending.retain(|_, (task, _)| *task != id);
        }
    }

    fn remove(&mut self, id: TaskId) {
        self.live.retain(|t| t.id != id);
        self.pending.retain(|_, (task, _)| *task != id);
    }

    /// Ends a task nothing could resume, loudly.
    fn evict(&mut self, id: TaskId, why: &str) {
        let Some(at) = self.live.iter().position(|t| t.id == id) else {
            return;
        };
        let task = self.live.remove(at);
        self.pending.retain(|_, (task, _)| *task != id);
        #[cfg(test)]
        let loud = !self.quiet;
        #[cfg(not(test))]
        let loud = true;
        debug_assert!(!loud, "the task under {:?} was evicted: {why}", task.key);
        self.evicted.push(task.key);
    }

    pub(crate) fn owns(&self, id: Id) -> bool {
        self.pending.contains_key(&id)
    }

    fn get(&mut self, id: TaskId) -> Option<&mut Task<C>> {
        self.live.iter_mut().find(|t| t.id == id)
    }

    fn is_live(&self, id: TaskId) -> bool {
        self.live.iter().any(|t| t.id == id)
    }

    /// Hands `reply` to the task that asked `id` and wakes the await.
    pub(crate) fn answer(&mut self, id: Id, reply: Answer<C>) {
        let Some((task, token)) = self.pending.remove(&id) else {
            return;
        };
        if let Some(live) = self.get(task) {
            let mut shared = live.shared.borrow_mut();
            shared.waiting.retain(|t| *t != token);
            shared.replies.push((token, reply));
            let waker = shared.waker(token);
            drop(shared);
            if let Some(waker) = waker {
                waker.wake();
            }
            self.ready.push_back(task);
        }
    }
}

/// Polls every ready task until each waits on the host or ends.
pub(crate) fn run<C: Core>(core: &mut C, inner: &mut Inner<C>) {
    while let Some(id) = inner.tasks.ready.pop_front() {
        drive(core, inner, id);
    }
}

fn drive<C: Core>(core: &mut C, inner: &mut Inner<C>, id: TaskId) {
    let Some(task) = inner.tasks.get(id) else {
        return; // aborted after it was readied
    };
    let Some(mut future) = task.future.take() else {
        return;
    };
    let shared = Rc::clone(&task.shared);
    let woken = Arc::clone(&task.woken);
    let waker = Waker::from(Arc::clone(&woken));
    let (mut idle, mut turns) = (0, 0);
    loop {
        woken.0.store(false, Ordering::Relaxed);
        if future
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_ready()
        {
            inner.tasks.remove(id);
            return;
        }
        let updates = std::mem::take(&mut shared.borrow_mut().updates);
        let progressed = !updates.is_empty();
        for (token, updater) in updates {
            if !inner.tasks.is_live(id) {
                return; // an earlier update aborted it
            }
            turns += 1;
            if turns > MAX_UPDATES {
                inner
                    .tasks
                    .evict(id, "it ran too many updates in one event");
                return;
            }
            let result = updater(core, &mut Cx::in_task(inner, id));
            let mut state = shared.borrow_mut();
            state.updated.push((token, result));
            let waker = state.waker(token);
            drop(state);
            if let Some(waker) = waker {
                waker.wake();
            }
        }
        if !inner.tasks.is_live(id) {
            return; // its own update aborted it
        }
        let mut state = shared.borrow_mut();
        for token in std::mem::take(&mut state.dropped) {
            state.waiting.retain(|t| *t != token);
            inner
                .tasks
                .pending
                .retain(|_, (task, t)| !(*task == id && *t == token));
        }
        let asks = std::mem::take(&mut state.asks);
        let progressed = progressed || !asks.is_empty();
        for (token, question) in asks {
            let asked = inner.questions.ask(question);
            inner.tasks.pending.insert(asked, (id, token));
            state.waiting.push(token);
        }
        let waiting = !state.waiting.is_empty();
        drop(state);
        if woken.0.load(Ordering::Relaxed) {
            if !progressed {
                idle += 1;
                if idle > MAX_IDLE {
                    inner
                        .tasks
                        .evict(id, "it woke itself without making progress");
                    return;
                }
            }
            continue;
        }
        if waiting {
            if let Some(task) = inner.tasks.get(id) {
                task.future = Some(future);
            }
        } else {
            inner
                .tasks
                .evict(id, "it awaits something nothing in the runtime can wake");
        }
        return;
    }
}

/// A task just started: what the person sees while it runs.
pub struct Started<'a, C: Core> {
    inner: &'a mut Inner<C>,
    id: TaskId,
}

impl<'a, C: Core> Started<'a, C> {
    pub(crate) fn new(inner: &'a mut Inner<C>, id: TaskId) -> Self {
        Self { inner, id }
    }

    /// Adds what the person sees from now on while the task runs; call it again for more. A
    /// write the task declares with an equal overlay takes that one over in the same event
    /// ([`Write::showing`](crate::Write::showing)). Whatever the task still holds goes when it
    /// ends, is aborted or is evicted.
    pub fn showing(&mut self, overlay: C::Overlay) -> &mut Self {
        let seq = self.inner.next_overlay();
        if let Some(task) = self.inner.tasks.get(self.id) {
            task.overlays.push((seq, overlay));
        }
        self
    }
}

impl<C: Core> fmt::Debug for Started<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Started").finish_non_exhaustive()
    }
}
