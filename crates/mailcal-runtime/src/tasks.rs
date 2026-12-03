//! Keyed tasks: straight-line async on the runtime's own executor.
//!
//! A task's future is polled only inside an update, with a waker that does nothing: it moves on
//! when the runtime lands a reply for it or runs an update it asked for. A task that waits on
//! anything else (a future from another crate, a question it no longer awaits) has nothing that
//! could ever resume it, and is evicted.

use std::{
    any::Any,
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    fmt,
    future::Future,
    marker::PhantomData,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use crate::{Core, Cx, Reply, cx::Inner, wire::Id};

type Updater<C> = Box<dyn for<'a> FnOnce(&mut C, &mut Cx<'a, C>) -> Box<dyn Any>>;
type Answer<C> = Reply<<C as Core>::Answer, <C as Core>::Refusal>;

/// What a task's awaitables and the executor share. Tokens number a task's awaits.
struct Shared<C: Core> {
    next_token: u64,
    /// Questions awaited, not yet handed to the host.
    asks: Vec<(u64, C::Question)>,
    /// Questions handed to the host whose reply is still awaited.
    waiting: Vec<u64>,
    /// Awaits dropped before their reply came.
    dropped: Vec<u64>,
    replies: Vec<(u64, Answer<C>)>,
    updates: Vec<(u64, Updater<C>)>,
    updated: Vec<(u64, Box<dyn Any>)>,
}

impl<C: Core> Shared<C> {
    fn token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }
}

/// A task's handle on the runtime. Its two awaitables are the only ones that work in a task.
pub struct Io<C: Core> {
    shared: Rc<RefCell<Shared<C>>>,
}

impl<C: Core> Io<C> {
    /// Asks the host `question`; resolves to its reply. If the task is aborted first, the reply
    /// never lands and the task is never resumed.
    pub fn ask(&self, question: C::Question) -> Ask<C> {
        Ask {
            shared: Rc::clone(&self.shared),
            question: Some(question),
            token: None,
        }
    }

    /// Runs `f` on the core's current state; resolves to what it returns. Read state here after
    /// an `await`, never from a value captured before it.
    pub fn update<R: 'static>(
        &self,
        f: impl for<'a> FnOnce(&mut C, &mut Cx<'a, C>) -> R + 'static,
    ) -> Update<C, R> {
        let updater: Updater<C> = Box::new(move |core, cx| Box::new(f(core, cx)));
        Update {
            shared: Rc::clone(&self.shared),
            updater: Some(updater),
            token: None,
            result: PhantomData,
        }
    }
}

impl<C: Core> fmt::Debug for Io<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Io").finish_non_exhaustive()
    }
}

/// A question a task awaits, from [`Io::ask`].
#[must_use = "a question is asked only when awaited"]
pub struct Ask<C: Core> {
    shared: Rc<RefCell<Shared<C>>>,
    question: Option<C::Question>,
    token: Option<u64>,
}

// Nothing in it is pinned: the question is moved out on the first poll.
impl<C: Core> Unpin for Ask<C> {}

impl<C: Core> Future for Ask<C> {
    type Output = Answer<C>;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let mut shared = this.shared.borrow_mut();
        let Some(token) = this.token else {
            let token = shared.token();
            let question = this.question.take().expect("an unasked question");
            shared.asks.push((token, question));
            this.token = Some(token);
            return Poll::Pending;
        };
        match shared.replies.iter().position(|(t, _)| *t == token) {
            Some(at) => {
                this.token = None;
                Poll::Ready(shared.replies.swap_remove(at).1)
            }
            None => Poll::Pending,
        }
    }
}

impl<C: Core> Drop for Ask<C> {
    fn drop(&mut self) {
        if let Some(token) = self.token
            && let Ok(mut shared) = self.shared.try_borrow_mut()
        {
            shared.asks.retain(|(t, _)| *t != token);
            shared.replies.retain(|(t, _)| *t != token);
            shared.dropped.push(token);
        }
    }
}

impl<C: Core> fmt::Debug for Ask<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ask")
            .field("question", &self.question)
            .finish_non_exhaustive()
    }
}

/// An update a task awaits, from [`Io::update`].
#[must_use = "an update runs only when awaited"]
pub struct Update<C: Core, R> {
    shared: Rc<RefCell<Shared<C>>>,
    updater: Option<Updater<C>>,
    token: Option<u64>,
    result: PhantomData<fn() -> R>,
}

impl<C: Core, R: 'static> Future for Update<C, R> {
    type Output = R;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<R> {
        let this = self.get_mut();
        let mut shared = this.shared.borrow_mut();
        if let Some(updater) = this.updater.take() {
            let token = shared.token();
            shared.updates.push((token, updater));
            this.token = Some(token);
            return Poll::Pending;
        }
        let token = this.token.expect("an update polled after it resolved");
        let at = shared.updated.iter().position(|(t, _)| *t == token);
        match at {
            Some(at) => {
                let result = shared.updated.swap_remove(at).1;
                Poll::Ready(
                    *result
                        .downcast::<R>()
                        .expect("an update returns its own type"),
                )
            }
            None => Poll::Pending,
        }
    }
}

impl<C: Core, R> fmt::Debug for Update<C, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Update").finish_non_exhaustive()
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
}

/// The live tasks, the questions they await, and which are ready to be polled.
pub(crate) struct Tasks<C: Core> {
    next: u64,
    live: Vec<Task<C>>,
    /// Questions asked by live tasks: the id, the task and the await's token. Nothing else.
    pending: BTreeMap<Id, (TaskId, u64)>,
    ready: VecDeque<TaskId>,
}

impl<C: Core> Tasks<C> {
    pub(crate) fn new() -> Self {
        Self {
            next: 0,
            live: Vec::new(),
            pending: BTreeMap::new(),
            ready: VecDeque::new(),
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
    /// update.
    pub(crate) fn spawn<F, Fut>(&mut self, key: C::Key, f: F)
    where
        F: FnOnce(Io<C>) -> Fut,
        Fut: Future<Output = ()> + 'static,
    {
        self.abort(&key);
        self.next += 1;
        let id = TaskId(self.next);
        let shared = Rc::new(RefCell::new(Shared {
            next_token: 0,
            asks: Vec::new(),
            waiting: Vec::new(),
            dropped: Vec::new(),
            replies: Vec::new(),
            updates: Vec::new(),
            updated: Vec::new(),
        }));
        let future = f(Io {
            shared: Rc::clone(&shared),
        });
        self.live.push(Task {
            key,
            id,
            future: Some(Box::pin(future)),
            shared,
        });
        self.ready.push_back(id);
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

    pub(crate) fn owns(&self, id: Id) -> bool {
        self.pending.contains_key(&id)
    }

    fn get(&mut self, id: TaskId) -> Option<&mut Task<C>> {
        self.live.iter_mut().find(|t| t.id == id)
    }

    /// Hands `reply` to the task that asked `id`.
    pub(crate) fn answer(&mut self, id: Id, reply: Answer<C>) {
        let Some((task, token)) = self.pending.remove(&id) else {
            return;
        };
        if let Some(live) = self.get(task) {
            let mut shared = live.shared.borrow_mut();
            shared.waiting.retain(|t| *t != token);
            shared.replies.push((token, reply));
            drop(shared);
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
    loop {
        if future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
        {
            inner.tasks.remove(id);
            return;
        }
        let updates = std::mem::take(&mut shared.borrow_mut().updates);
        if !updates.is_empty() {
            for (token, updater) in updates {
                let result = updater(core, &mut Cx::new(inner));
                shared.borrow_mut().updated.push((token, result));
            }
            if inner.tasks.get(id).is_none() {
                return; // its own update aborted it
            }
            continue;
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
        let stalled = state.waiting.is_empty();
        drop(state);
        if stalled {
            // Nothing the runtime holds can resume it.
            inner.tasks.remove(id);
        } else if let Some(task) = inner.tasks.get(id) {
            task.future = Some(future);
        }
        return;
    }
}
