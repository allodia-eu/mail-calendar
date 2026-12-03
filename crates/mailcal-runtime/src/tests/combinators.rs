//! Combinators a core might bring into a task. They hold nothing of the runtime's; they only
//! honour wakers, and `Unordered` polls a child only once its waker fired.

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Wake, Waker},
};

use super::toy::{Job, Toy};
use crate::Io;

/// A task for `Intent::Run`.
pub(crate) fn job<F: Future<Output = ()> + 'static>(f: impl FnOnce(Io<Toy>) -> F + 'static) -> Job {
    Box::new(move |io| Box::pin(f(io)))
}

type Child<T> = Pin<Box<dyn Future<Output = T>>>;

#[derive(Default)]
struct Woken {
    children: Mutex<Vec<usize>>,
    parent: Mutex<Option<Waker>>,
}

struct ChildWaker {
    index: usize,
    woken: Arc<Woken>,
}

impl Wake for ChildWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.woken.children.lock().unwrap().push(self.index);
        if let Some(parent) = self.woken.parent.lock().unwrap().as_ref() {
            parent.wake_by_ref();
        }
    }
}

/// Runs every child at once; resolves with their outputs in the order they finished.
pub(crate) struct Unordered<T> {
    children: Vec<Option<Child<T>>>,
    woken: Arc<Woken>,
    done: Vec<T>,
    started: bool,
}

impl<T> Unordered<T> {
    pub(crate) fn new(children: Vec<Child<T>>) -> Self {
        Self {
            children: children.into_iter().map(Some).collect(),
            woken: Arc::default(),
            done: Vec::new(),
            started: false,
        }
    }
}

// Its children are boxed, and it projects no pin.
impl<T> Unpin for Unordered<T> {}

impl<T> Future for Unordered<T> {
    type Output = Vec<T>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Vec<T>> {
        let this = &mut *self;
        *this.woken.parent.lock().unwrap() = Some(cx.waker().clone());
        let due: Vec<usize> = if this.started {
            std::mem::take(&mut *this.woken.children.lock().unwrap())
        } else {
            this.started = true;
            (0..this.children.len()).collect()
        };
        for index in due {
            let Some(child) = this.children[index].as_mut() else {
                continue;
            };
            let waker = Waker::from(Arc::new(ChildWaker {
                index,
                woken: Arc::clone(&this.woken),
            }));
            if let Poll::Ready(out) = child.as_mut().poll(&mut Context::from_waker(&waker)) {
                this.done.push(out);
                this.children[index] = None;
            }
        }
        if this.children.iter().all(Option::is_none) {
            Poll::Ready(std::mem::take(&mut this.done))
        } else {
            Poll::Pending
        }
    }
}

/// Resolves with the first of two futures to finish, dropping the other.
pub(crate) struct Race<A, B>(pub(crate) Option<A>, pub(crate) Option<B>);

impl<A: Future + Unpin, B: Future<Output = A::Output> + Unpin> Future for Race<A, B> {
    type Output = A::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<A::Output> {
        let this = &mut *self;
        if let Some(Poll::Ready(out)) = this.0.as_mut().map(|a| Pin::new(a).poll(cx)) {
            this.1 = None;
            return Poll::Ready(out);
        }
        if let Some(Poll::Ready(out)) = this.1.as_mut().map(|b| Pin::new(b).poll(cx)) {
            this.0 = None;
            return Poll::Ready(out);
        }
        Poll::Pending
    }
}
