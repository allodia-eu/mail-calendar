//! The executor of keyed tasks. Its interface to the rest of the runtime is [`Tasks::spawn`],
//! [`Tasks::abort`], [`Tasks::owns`], [`Tasks::answer`] and [`run`]; it reaches the rest only
//! through `Inner::questions` and [`Cx`].
//!
//! A task is polled only inside an event: when it starts, and when a reply or an update result
//! wakes it. A task that waits with nothing the runtime holds able to wake it (a future from
//! another crate, a combinator that drops wakers), or that takes more than [`MAX_TURNS`] polls and
//! updates without waiting on the host, is evicted: listed in the event's output, and a panic in a
//! debug build.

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
};

/// The polls and updates one task may take within one event before it waits on the host.
pub(crate) const MAX_TURNS: usize = 1_000;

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
    /// What the person sees while it runs, until a write of its own takes over.
    overlay: Option<C::Overlay>,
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
            overlay: None,
        });
        self.ready.push_back(id);
        id
    }

    /// The overlays of the live tasks, oldest first.
    pub(crate) fn overlays(&self) -> impl Iterator<Item = &C::Overlay> {
        self.live.iter().filter_map(|t| t.overlay.as_ref())
    }

    /// Drops the overlay of task `id`: a write of its own took over.
    pub(crate) fn release(&mut self, id: TaskId) {
        if let Some(task) = self.get(id) {
            task.overlay = None;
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
    let mut turns = 0;
    loop {
        turns += 1;
        if turns > MAX_TURNS {
            inner
                .tasks
                .evict(id, "it took too many turns without waiting on the host");
            return;
        }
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
        for (token, updater) in updates {
            if !inner.tasks.is_live(id) {
                return; // an earlier update aborted it
            }
            turns += 1;
            if turns > MAX_TURNS {
                inner
                    .tasks
                    .evict(id, "it took too many turns without waiting on the host");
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
        for (token, question) in std::mem::take(&mut state.asks) {
            let asked = inner.questions.ask(question);
            inner.tasks.pending.insert(asked, (id, token));
            state.waiting.push(token);
        }
        let waiting = !state.waiting.is_empty();
        drop(state);
        if woken.0.load(Ordering::Relaxed) {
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
    tasks: &'a mut Tasks<C>,
    id: TaskId,
}

impl<'a, C: Core> Started<'a, C> {
    pub(crate) fn new(tasks: &'a mut Tasks<C>, id: TaskId) -> Self {
        Self { tasks, id }
    }

    /// What the person sees from now on while the task runs. The first write the task declares
    /// with an overlay takes over from it in the same event; if the task ends without one, is
    /// aborted or evicted, it goes.
    pub fn showing(&mut self, overlay: C::Overlay) -> &mut Self {
        if let Some(task) = self.tasks.get(self.id) {
            task.overlay = Some(overlay);
        }
        self
    }
}

impl<C: Core> fmt::Debug for Started<'_, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Started").finish_non_exhaustive()
    }
}
