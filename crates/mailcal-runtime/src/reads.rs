//! Declared reads: one question per needed query, cached, dropped when no longer needed, asked
//! again on a change, retried after a failure.

use crate::{
    Core, Reply,
    wire::{Id, Time, backoff},
};

/// Where a needed read stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Asked, with no answer yet.
    Loading,
    /// Answered. A refresh may be on its way; the answer stays until it lands.
    Ready,
    /// The last attempt failed. With `retryable` the runtime asks again after a pause; without,
    /// it waits for a change notice or a reconnect.
    Failed {
        /// Whether the runtime asks again by itself.
        retryable: bool,
    },
}

/// A needed read as a snapshot sees it.
#[derive(Debug)]
pub struct Read<'a, A> {
    /// Where the read stands.
    pub status: Status,
    /// The latest answer that landed, kept through a refresh or a failure.
    pub value: Option<&'a A>,
}

struct Entry<C: Core> {
    query: C::Query,
    /// The answer that landed, with the id of the question it answered.
    value: Option<(Id, C::Answer)>,
    status: Status,
    /// The one request whose answer may land. An older one is forgotten, so its answer is
    /// dropped.
    asking: Option<Id>,
    /// Must be asked at the next reconcile.
    due: bool,
    failures: u32,
    retry_at: Option<Time>,
}

/// Every needed read, in the order the core declared them.
pub(crate) struct Reads<C: Core> {
    entries: Vec<Entry<C>>,
}

impl<C: Core> Reads<C> {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub(crate) fn asking(&self) -> usize {
        self.entries.iter().filter(|e| e.asking.is_some()).count()
    }

    pub(crate) fn owns(&self, id: Id) -> bool {
        self.entries.iter().any(|e| e.asking == Some(id))
    }

    pub(crate) fn read(&self, query: &C::Query) -> Option<Read<'_, C::Answer>> {
        let entry = self.entries.iter().find(|e| e.query == *query)?;
        Some(Read {
            status: entry.status,
            value: entry.value.as_ref().map(|(_, answer)| answer),
        })
    }

    /// Replaces the needs with `queries`, then asks every query that is new, due or whose retry
    /// time has come. An entry no longer needed goes with its cache and its request.
    pub(crate) fn reconcile(
        &mut self,
        queries: Vec<C::Query>,
        now: Time,
        mut ask: impl FnMut(C::Question) -> Id,
    ) {
        let mut old = std::mem::take(&mut self.entries);
        for query in queries {
            let entry = match old.iter().position(|e| e.query == query) {
                Some(at) => old.swap_remove(at),
                None => Entry {
                    query,
                    value: None,
                    status: Status::Loading,
                    asking: None,
                    due: true,
                    failures: 0,
                    retry_at: None,
                },
            };
            self.entries.push(entry);
        }
        for entry in &mut self.entries {
            let retry = entry.retry_at.is_some_and(|at| at <= now);
            if entry.due || retry {
                entry.asking = Some(ask(C::question(&entry.query)));
                entry.due = false;
                entry.retry_at = None;
            }
        }
    }

    /// Lands `reply` if it answers the latest request of a needed query.
    pub(crate) fn answer(&mut self, id: Id, reply: Reply<C::Answer, C::Refusal>, now: Time) {
        let Some(entry) = self.entries.iter_mut().find(|e| e.asking == Some(id)) else {
            return;
        };
        entry.asking = None;
        let retryable = match reply {
            Reply::Answer(answer) => {
                entry.value = Some((id, answer));
                entry.status = Status::Ready;
                entry.failures = 0;
                return;
            }
            Reply::Failed { retryable } => retryable,
            // A verdict is not an answer to a read: the host is wrong, and asking again would
            // not change that.
            Reply::Accepted | Reply::Refused(_) => false,
        };
        entry.status = Status::Failed { retryable };
        entry.failures = entry.failures.saturating_add(1);
        entry.retry_at = retryable.then(|| now.after(backoff(entry.failures)));
    }

    /// Marks every read `change` affects as due, forgetting the request in flight: its answer
    /// may predate the change, so it is dropped when it comes.
    pub(crate) fn changed(&mut self, change: &C::Change) {
        self.mark_due(|query| C::affects(change, query));
    }

    /// Marks every read due.
    pub(crate) fn reconnected(&mut self) {
        self.mark_due(|_| true);
    }

    fn mark_due(&mut self, affected: impl Fn(&C::Query) -> bool) {
        for entry in self.entries.iter_mut().filter(|e| affected(&e.query)) {
            entry.asking = None;
            entry.due = true;
            entry.failures = 0;
            entry.retry_at = None;
        }
    }

    /// Whether every read `change` affects holds an answer to a question asked at or after
    /// `since`.
    pub(crate) fn fresh_since(&self, change: &C::Change, since: Id) -> bool {
        self.entries
            .iter()
            .filter(|e| C::affects(change, &e.query))
            .all(|e| e.value.as_ref().is_some_and(|(id, _)| *id >= since))
    }

    /// The earliest retry.
    pub(crate) fn next_retry(&self) -> Option<Time> {
        self.entries.iter().filter_map(|e| e.retry_at).min()
    }
}
