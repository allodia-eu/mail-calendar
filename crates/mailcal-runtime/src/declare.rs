//! What a core declares to the runtime.

use std::fmt::Debug;

use crate::{Cx, Data};

/// A core: plain state that declares what it reads, handles intents, and derives its surfaces'
/// snapshots. The [`Runtime`](crate::Runtime) does the asking, caching, overlays, tasks and timers.
pub trait Core: Sized + 'static {
    /// What the person asked for.
    type Intent: 'static;
    /// A read the core needs, as a key: two equal queries share one question and one answer.
    type Query: Clone + Eq + Debug + 'static;
    /// What the host is asked: a read, a write, or a task's question.
    type Question: Clone + Debug + 'static;
    /// The answer to a read.
    type Answer: 'static;
    /// Why the server refused a write.
    type Refusal: 'static;
    /// What changed on the server, from a change notice or from a write the core made. Its reads
    /// are matched with [`Core::affects`].
    type Change: 'static;
    /// What the person sees while a write or a task is pending: a hidden row, a moved message.
    /// Equal overlays are how a write takes one over from its task.
    type Overlay: PartialEq + 'static;
    /// What the core says to the person, such as a refused write.
    type Notice: 'static;
    /// What a task or a timer protects. Tasks and timers have keys of their own: a new task under
    /// a key replaces the task under it, a new timer the timer, and a task never replaces a timer.
    type Key: Clone + Eq + Debug + 'static;
    /// A surface the host draws.
    type Surface: Copy + Eq + Debug + 'static;
    /// A surface's snapshot. A surface is announced only when it differs from the last one.
    type Snapshot: PartialEq + 'static;

    /// Every surface, in the order the runtime derives and announces them.
    const SURFACES: &'static [Self::Surface];

    /// The question that asks for `query`.
    fn question(query: &Self::Query) -> Self::Question;

    /// Whether `change` may have changed what `query` answers.
    fn affects(change: &Self::Change, query: &Self::Query) -> bool;

    /// What the core needs read now. Pure and cheap: it reads state and declares, and never
    /// mutates. The runtime calls it after every event.
    ///
    /// It sees the core's state, not the answers: a read that depends on another read's answer
    /// is a task that asks the first, stores what it needs through [`Io::update`](crate::Io::update),
    /// and lets `needs` declare the second.
    fn needs(&self, needs: &mut Needs<Self::Query>);

    /// Applies an intent. Reads are not made here: state changes, and [`Core::needs`] declares
    /// what that state needs.
    fn intent(&mut self, cx: &mut Cx<'_, Self>, intent: Self::Intent);

    /// The snapshot of `surface`, derived from the core's state and the runtime's data.
    fn snapshot(&self, surface: Self::Surface, data: &Data<'_, Self>) -> Self::Snapshot;
}

/// The reads a core needs, collected by [`Core::needs`]. A query declared twice is one need.
#[derive(Debug)]
pub struct Needs<Q> {
    queries: Vec<Q>,
}

impl<Q: Eq> Needs<Q> {
    pub(crate) fn new() -> Self {
        Self {
            queries: Vec::new(),
        }
    }

    /// Declares that `query` is needed.
    pub fn need(&mut self, query: Q) {
        if !self.queries.contains(&query) {
            self.queries.push(query);
        }
    }

    pub(crate) fn into_queries(self) -> Vec<Q> {
        self.queries
    }
}
