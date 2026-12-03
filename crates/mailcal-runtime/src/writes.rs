//! Declared writes: the change, the overlay the person sees meanwhile, and the notice a refusal
//! raises. Each write owns its overlay.

use crate::{
    Core, Reply,
    reads::Reads,
    wire::{Id, NoticeId},
};

type OnRefused<C> = Box<dyn FnOnce(<C as Core>::Refusal) -> <C as Core>::Notice>;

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
    pub(crate) overlay: Option<C::Overlay>,
    pub(crate) on_refused: Option<OnRefused<C>>,
    state: State,
}

/// What a reply to a write did.
pub(crate) enum Verdict<C: Core> {
    /// Not a write's reply.
    Unknown,
    /// Applied: the reads its change affects are asked again.
    Accepted,
    /// Refused, with the notice to raise if the write declared one.
    Refused(Option<C::Notice>),
    /// Unknown whether applied: the overlay is gone, and the affected reads are asked again.
    Failed,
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

    pub(crate) fn add(&mut self, id: Id, change: C::Change) -> &mut Entry<C> {
        self.entries.push(Entry {
            id,
            change,
            overlay: None,
            on_refused: None,
            state: State::Pending,
        });
        self.entries.last_mut().expect("just pushed")
    }

    pub(crate) fn overlays(&self) -> impl Iterator<Item = &C::Overlay> {
        self.entries.iter().filter_map(|e| e.overlay.as_ref())
    }

    /// Settles the write `id` asked for. `next` is the id the next question will carry.
    pub(crate) fn answer(
        &mut self,
        id: Id,
        reply: Reply<C::Answer, C::Refusal>,
        next: Id,
        reads: &mut Reads<C>,
    ) -> Verdict<C> {
        let Some(at) = self
            .entries
            .iter()
            .position(|e| e.id == id && matches!(e.state, State::Pending))
        else {
            return Verdict::Unknown;
        };
        match reply {
            Reply::Accepted => {
                let entry = &mut self.entries[at];
                entry.state = State::Accepted { since: next };
                reads.changed(&entry.change);
                Verdict::Accepted
            }
            Reply::Refused(reason) => {
                let entry = self.entries.remove(at);
                Verdict::Refused(entry.on_refused.map(|notice| notice(reason)))
            }
            // A transport failure, or an answer that is no verdict: server data wins.
            Reply::Failed { .. } | Reply::Answer(_) => {
                let entry = self.entries.remove(at);
                reads.changed(&entry.change);
                Verdict::Failed
            }
        }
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

/// A write being declared: what the person sees until it settles, and what a refusal says.
pub struct Write<'a, C: Core> {
    entry: &'a mut Entry<C>,
}

impl<'a, C: Core> Write<'a, C> {
    pub(crate) fn new(entry: &'a mut Entry<C>) -> Self {
        Self { entry }
    }

    /// The id of the write's question.
    pub fn id(&self) -> Id {
        self.entry.id
    }

    /// What the person sees until the server's data shows the write, or it is refused.
    pub fn showing(&mut self, overlay: C::Overlay) -> &mut Self {
        self.entry.overlay = Some(overlay);
        self
    }

    /// The notice a refusal raises.
    pub fn if_refused(
        &mut self,
        notice: impl FnOnce(C::Refusal) -> C::Notice + 'static,
    ) -> &mut Self {
        self.entry.on_refused = Some(Box::new(notice));
        self
    }
}

impl<C: Core> std::fmt::Debug for Write<'_, C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Write")
            .field("id", &self.entry.id)
            .field("showing", &self.entry.overlay.is_some())
            .finish_non_exhaustive()
    }
}

/// The notices raised and not dismissed, oldest first.
pub(crate) struct Notices<N> {
    next: u64,
    raised: Vec<(NoticeId, N)>,
}

impl<N> Notices<N> {
    pub(crate) fn new() -> Self {
        Self {
            next: 1,
            raised: Vec::new(),
        }
    }

    pub(crate) fn raise(&mut self, notice: N) -> NoticeId {
        let id = NoticeId::from_raw(self.next);
        self.next += 1;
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
