//! Declared writes: the change, the overlay the person sees meanwhile, and the notices a refusal
//! or a failure raises. Each write owns its overlay.

use crate::{
    Core, Reply,
    cx::Inner,
    executor::TaskId,
    reads::Reads,
    wire::{Id, NoticeId, bump},
};

type OnRefused<C> = Box<dyn FnOnce(<C as Core>::Refusal) -> <C as Core>::Notice>;
type OnFailed<C> = Box<dyn FnOnce() -> <C as Core>::Notice>;

/// How the server settled a write, as a task that awaits it sees it ([`Io::write`]).
///
/// [`Io::write`]: crate::Io::write
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The server applied it.
    Accepted,
    /// The server refused it; its notice is raised.
    Refused,
    /// It failed in transport: whether it was applied is unknown. Its notice is raised.
    Failed,
}

enum State {
    /// Asked, no verdict yet.
    Pending,
    /// The server applied it. The overlay stays until every read the write affects holds an
    /// answer to a question with an id at or above this one.
    Accepted { since: Id },
}

pub(crate) struct Entry<C: Core> {
    id: Id,
    change: C::Change,
    /// The overlay, with its place in the order overlays were declared.
    overlay: Option<(u64, C::Overlay)>,
    on_refused: Option<OnRefused<C>>,
    on_failed: Option<OnFailed<C>>,
    /// The task awaiting the outcome, and the token of its await.
    awaited: Option<(TaskId, u64)>,
    state: State,
}

/// What a reply to a write settled: the notice to raise and the task await to resolve.
pub(crate) struct Settled<C: Core> {
    pub(crate) notice: Option<C::Notice>,
    pub(crate) awaited: Option<(TaskId, u64, Outcome)>,
}

/// The writes whose overlays still show.
pub(crate) struct Writes<C: Core> {
    entries: Vec<Entry<C>>,
}

impl<C: Core> Writes<C> {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Adds a pending write; returns where it is, for its [`Write`].
    pub(crate) fn add(&mut self, id: Id, change: C::Change) -> usize {
        self.entries.push(Entry {
            id,
            change,
            overlay: None,
            on_refused: None,
            on_failed: None,
            awaited: None,
            state: State::Pending,
        });
        self.entries.len() - 1
    }

    /// The overlays, each with its place in the declaration order.
    pub(crate) fn overlays(&self) -> impl Iterator<Item = (u64, &C::Overlay)> {
        self.entries
            .iter()
            .filter_map(|e| e.overlay.as_ref().map(|(seq, overlay)| (*seq, overlay)))
    }

    /// Settles the write `id` asked for, if it is one. `next` is the id the next question will
    /// carry.
    pub(crate) fn answer(
        &mut self,
        id: Id,
        reply: Reply<C::Answer, C::Refusal>,
        next: Id,
        reads: &mut Reads<C>,
    ) -> Option<Settled<C>> {
        let at = self
            .entries
            .iter()
            .position(|e| e.id == id && matches!(e.state, State::Pending))?;
        let (notice, outcome) = match reply {
            Reply::Accepted => {
                let entry = &mut self.entries[at];
                entry.state = State::Accepted { since: next };
                reads.changed(&entry.change, next);
                (None, Outcome::Accepted)
            }
            Reply::Refused(reason) => {
                let entry = self.entries.remove(at);
                let notice = entry.on_refused.map(|notice| notice(reason));
                return Some(Settled {
                    notice,
                    awaited: entry
                        .awaited
                        .map(|(task, token)| (task, token, Outcome::Refused)),
                });
            }
            // A transport failure, or an answer that is no verdict: server data wins.
            Reply::Failed { .. } | Reply::Answer(_) => {
                let entry = self.entries.remove(at);
                reads.changed(&entry.change, next);
                let notice = entry.on_failed.map(|notice| notice());
                return Some(Settled {
                    notice,
                    awaited: entry
                        .awaited
                        .map(|(task, token)| (task, token, Outcome::Failed)),
                });
            }
        };
        let awaited = self.entries[at].awaited.take();
        Some(Settled {
            notice,
            awaited: awaited.map(|(task, token)| (task, token, outcome)),
        })
    }

    /// Drops every accepted write whose affected reads all hold answers asked after it was
    /// accepted.
    pub(crate) fn retire(&mut self, reads: &Reads<C>) {
        self.entries.retain(|e| match e.state {
            State::Pending => true,
            State::Accepted { since } => !reads.fresh_since(&e.change, since),
        });
    }
}

/// A write being declared: what the person sees until it settles, and what a refusal or a
/// failure says.
pub struct Write<'a, C: Core> {
    inner: &'a mut Inner<C>,
    at: usize,
    task: Option<TaskId>,
}

impl<'a, C: Core> Write<'a, C> {
    pub(crate) fn new(inner: &'a mut Inner<C>, at: usize, task: Option<TaskId>) -> Self {
        Self { inner, at, task }
    }

    fn entry(&mut self) -> &mut Entry<C> {
        &mut self.inner.writes.entries[self.at]
    }

    /// The id of the write's question.
    pub fn id(&self) -> Id {
        self.inner.writes.entries[self.at].id
    }

    /// What the person sees until the server's data shows the write, or it is refused or fails.
    ///
    /// Declared from a task that holds an equal overlay ([`Started::showing`]), it takes that
    /// one over in the same event, keeping its place in the order: there is no moment without
    /// it. The task's other overlays stay with the task.
    ///
    /// [`Started::showing`]: crate::Started::showing
    pub fn showing(&mut self, overlay: C::Overlay) -> &mut Self {
        let taken = self
            .task
            .and_then(|task| self.inner.tasks.take_overlay(task, &overlay));
        let seq = taken.unwrap_or_else(|| self.inner.next_overlay());
        self.entry().overlay = Some((seq, overlay));
        self
    }

    /// The notice a refusal raises.
    pub fn if_refused(
        &mut self,
        notice: impl FnOnce(C::Refusal) -> C::Notice + 'static,
    ) -> &mut Self {
        self.entry().on_refused = Some(Box::new(notice));
        self
    }

    /// The notice a transport failure raises: nobody knows whether the write was applied, and
    /// what the person sees goes back to the server's data.
    pub fn if_failed(&mut self, notice: impl FnOnce() -> C::Notice + 'static) -> &mut Self {
        self.entry().on_failed = Some(Box::new(notice));
        self
    }

    /// Resolves the await `token` of the task that declared it once the write is settled.
    pub(crate) fn awaited_by(&mut self, token: u64) {
        let task = self.task.expect("only a task awaits a write");
        self.entry().awaited = Some((task, token));
    }
}

impl<C: Core> std::fmt::Debug for Write<'_, C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let entry = &self.inner.writes.entries[self.at];
        f.debug_struct("Write")
            .field("id", &entry.id)
            .field("showing", &entry.overlay.is_some())
            .finish_non_exhaustive()
    }
}

/// The notices raised and not dismissed, oldest first.
pub(crate) struct Notices<N> {
    next: u64,
    raised: Vec<(NoticeId, N)>,
}

impl<N> Notices<N> {
    pub(crate) fn new(first: u64) -> Self {
        Self {
            next: first,
            raised: Vec::new(),
        }
    }

    pub(crate) fn raise(&mut self, notice: N) -> NoticeId {
        let id = NoticeId::from_raw(bump(&mut self.next));
        self.raised.push((id, notice));
        id
    }

    pub(crate) fn dismiss(&mut self, id: NoticeId) {
        self.raised.retain(|(raised, _)| *raised != id);
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (NoticeId, &N)> {
        self.raised.iter().map(|(id, notice)| (*id, notice))
    }
}
