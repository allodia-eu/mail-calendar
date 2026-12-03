//! A task's awaitables: a question to the host ([`Ask`]), a turn with the core ([`Update`]) and
//! the outcome of a write it declared ([`Io::write`]).
//!
//! Each awaitable keeps the waker it was last polled with and is woken when its reply or its
//! result lands, so a task may await several at once through any combinator that honours wakers.

use std::{
    any::Any,
    cell::RefCell,
    fmt,
    future::Future,
    marker::PhantomData,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use crate::{
    Core, Cx, Reply,
    writes::{Outcome, Write},
};

pub(crate) type Updater<C> = Box<dyn for<'a> FnOnce(&mut C, &mut Cx<'a, C>) -> Box<dyn Any>>;
pub(crate) type Answer<C> = Reply<<C as Core>::Answer, <C as Core>::Refusal>;

/// What a task's awaitables and the executor share. Tokens number a task's awaits.
pub(crate) struct Shared<C: Core> {
    next_token: u64,
    /// Questions awaited, not yet handed to the host.
    pub(crate) asks: Vec<(u64, C::Question)>,
    /// Questions handed to the host whose reply is still awaited.
    pub(crate) waiting: Vec<u64>,
    /// Awaits dropped before their reply came.
    pub(crate) dropped: Vec<u64>,
    pub(crate) replies: Vec<(u64, Answer<C>)>,
    pub(crate) updates: Vec<(u64, Updater<C>)>,
    pub(crate) updated: Vec<(u64, Box<dyn Any>)>,
    /// Outcomes of writes the task awaits.
    pub(crate) outcomes: Vec<(u64, Outcome)>,
    /// The waker each pending await was last polled with.
    wakers: Vec<(u64, Waker)>,
}

impl<C: Core> Shared<C> {
    pub(crate) fn new() -> Self {
        Self {
            next_token: 0,
            asks: Vec::new(),
            waiting: Vec::new(),
            dropped: Vec::new(),
            replies: Vec::new(),
            updates: Vec::new(),
            updated: Vec::new(),
            outcomes: Vec::new(),
            wakers: Vec::new(),
        }
    }

    pub(crate) fn token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }

    fn park(&mut self, token: u64, waker: &Waker) {
        match self.wakers.iter_mut().find(|(t, _)| *t == token) {
            Some((_, kept)) => kept.clone_from(waker),
            None => self.wakers.push((token, waker.clone())),
        }
    }

    fn forget(&mut self, token: u64) {
        self.wakers.retain(|(t, _)| *t != token);
    }

    /// Takes the waker of the await `token`, to wake once its reply or result is in.
    pub(crate) fn waker(&mut self, token: u64) -> Option<Waker> {
        let at = self.wakers.iter().position(|(t, _)| *t == token)?;
        Some(self.wakers.swap_remove(at).1)
    }
}

/// A task's handle on the runtime. Its awaitables are the only ones that work in a task.
pub struct Io<C: Core> {
    shared: Rc<RefCell<Shared<C>>>,
}

impl<C: Core> Io<C> {
    pub(crate) fn new(shared: Rc<RefCell<Shared<C>>>) -> Self {
        Self { shared }
    }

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

impl<C: Core> Io<C> {
    /// Declares a write, as [`Cx::write`] does, and resolves to how the server settled it.
    /// `declare` says what the person sees meanwhile and what a refusal or failure says; the
    /// overlay, its retirement and the notices behave as for any write.
    pub fn write<D>(
        &self,
        question: C::Question,
        change: C::Change,
        declare: D,
    ) -> impl Future<Output = Outcome> + use<C, D>
    where
        D: for<'w, 'c> FnOnce(&'w mut Write<'c, C>) + 'static,
    {
        let shared = Rc::clone(&self.shared);
        let declared = self.update(move |_: &mut C, cx| {
            let token = shared.borrow_mut().token();
            let mut write = cx.write(question, change);
            declare(&mut write);
            write.awaited_by(token);
            shared.borrow_mut().waiting.push(token);
            token
        });
        let shared = Rc::clone(&self.shared);
        async move {
            let token = declared.await;
            Settle {
                shared,
                token: Some(token),
            }
            .await
        }
    }
}

/// The outcome of a write a task awaits.
struct Settle<C: Core> {
    shared: Rc<RefCell<Shared<C>>>,
    token: Option<u64>,
}

impl<C: Core> Future for Settle<C> {
    type Output = Outcome;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Outcome> {
        let this = self.get_mut();
        let token = this
            .token
            .expect("a write's outcome polled after it resolved");
        let mut shared = this.shared.borrow_mut();
        if let Some(at) = shared.outcomes.iter().position(|(t, _)| *t == token) {
            this.token = None;
            shared.forget(token);
            Poll::Ready(shared.outcomes.swap_remove(at).1)
        } else {
            shared.park(token, cx.waker());
            Poll::Pending
        }
    }
}

impl<C: Core> Drop for Settle<C> {
    fn drop(&mut self) {
        if let Some(token) = self.token
            && let Ok(mut shared) = self.shared.try_borrow_mut()
        {
            shared.waiting.retain(|t| *t != token);
            shared.outcomes.retain(|(t, _)| *t != token);
            shared.forget(token);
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

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let mut shared = this.shared.borrow_mut();
        let token = if let Some(token) = this.token {
            token
        } else {
            let token = shared.token();
            let question = this.question.take().expect("an unasked question");
            shared.asks.push((token, question));
            this.token = Some(token);
            token
        };
        if let Some(at) = shared.replies.iter().position(|(t, _)| *t == token) {
            this.token = None;
            shared.forget(token);
            Poll::Ready(shared.replies.swap_remove(at).1)
        } else {
            shared.park(token, cx.waker());
            Poll::Pending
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
            shared.forget(token);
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

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<R> {
        let this = self.get_mut();
        let mut shared = this.shared.borrow_mut();
        if let Some(updater) = this.updater.take() {
            let token = shared.token();
            shared.updates.push((token, updater));
            this.token = Some(token);
        }
        let token = this.token.expect("an update polled after it resolved");
        if let Some(at) = shared.updated.iter().position(|(t, _)| *t == token) {
            this.token = None;
            shared.forget(token);
            let result = shared.updated.swap_remove(at).1;
            Poll::Ready(
                *result
                    .downcast::<R>()
                    .expect("an update returns its own type"),
            )
        } else {
            shared.park(token, cx.waker());
            Poll::Pending
        }
    }
}

impl<C: Core, R> Drop for Update<C, R> {
    fn drop(&mut self) {
        if let Some(token) = self.token
            && let Ok(mut shared) = self.shared.try_borrow_mut()
        {
            shared.updates.retain(|(t, _)| *t != token);
            shared.updated.retain(|(t, _)| *t != token);
            shared.forget(token);
        }
    }
}

impl<C: Core, R> fmt::Debug for Update<C, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Update").finish_non_exhaustive()
    }
}
