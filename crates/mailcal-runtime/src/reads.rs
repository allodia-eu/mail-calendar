//! Declared reads: at most one request in flight per needed query, cached, dropped when no longer
//! needed, asked again after a change, retried after a failure.

use crate::{
    Core, Reply,
    wire::{Id, Time, backoff},
};

/// How many answers of queries that left the needs are kept, to show while they are asked again
/// if they come back.
const RECENT: usize = 16;

/// The last answer of a query that left the needs, with the id it answered.
type Kept<C> = (<C as Core>::Query, (Id, <C as Core>::Answer));

/// Where a needed read stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// No answer since the query became needed. A value is one kept from when it was needed
    /// before, shown while it is asked again.
    Loading,
    /// Answered.
    Ready,
    /// The last request failed. With `retryable` the runtime asks again after a pause; without,
    /// it waits for a change notice or a reconnect.
    Failed {
        /// Whether the runtime asks again by itself.
        retryable: bool,
    },
}

/// A needed read as a snapshot sees it.
#[derive(Debug, PartialEq)]
pub struct Read<'a, A> {
    /// Where the read stands.
    pub status: Status,
    /// The latest answer that landed, kept through a refresh or a failure.
    pub value: Option<&'a A>,
    /// Whether a request for it is on its way.
    pub asking: bool,
}

struct Entry<C: Core> {
    query: C::Query,
    /// The answer that landed, with the id of the question it answered.
    value: Option<(Id, C::Answer)>,
    status: Status,
    /// The one request in flight.
    asking: Option<Id>,
    /// A change came while `asking` was in flight: its answer may predate it.
    stale: bool,
    /// The first id asked after the latest change that affected it. A value below it may predate
    /// the change.
    changed: Id,
    /// Must be asked at the next reconcile.
    due: bool,
    failures: u32,
    retry_at: Option<Time>,
}

/// Every needed read, in the order the core declared them, and the last answers of a few that
/// left.
pub(crate) struct Reads<C: Core> {
    entries: Vec<Entry<C>>,
    /// Newest first.
    recent: Vec<Kept<C>>,
}

impl<C: Core> Reads<C> {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            recent: Vec::new(),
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
            asking: entry.asking.is_some(),
        })
    }

    /// Replaces the needs with `queries`, then asks every query that has no request in flight and
    /// is new, due or whose retry time has come. A query no longer needed takes its request with
    /// it; its answer is kept a while among the recent ones.
    pub(crate) fn reconcile(
        &mut self,
        queries: Vec<C::Query>,
        now: Time,
        mut ask: impl FnMut(C::Question) -> Id,
    ) {
        let mut old = std::mem::take(&mut self.entries);
        for query in queries {
            let entry = if let Some(at) = old.iter().position(|e| e.query == query) {
                old.remove(at)
            } else {
                let kept = self.recent.iter().position(|(q, _)| *q == query);
                Entry {
                    query,
                    value: kept.map(|at| self.recent.remove(at).1),
                    status: Status::Loading,
                    asking: None,
                    stale: false,
                    changed: Id::from_raw(0),
                    due: true,
                    failures: 0,
                    retry_at: None,
                }
            };
            self.entries.push(entry);
        }
        // Only a value no change has overtaken is kept: one that may predate a change (a write
        // the server applied, say) must never be shown again.
        for gone in old {
            if let Some(value) = gone.value.filter(|(id, _)| *id >= gone.changed) {
                self.recent.insert(0, (gone.query, value));
            }
        }
        self.recent.truncate(RECENT);
        for entry in &mut self.entries {
            let retry = entry.retry_at.is_some_and(|at| at <= now);
            if entry.asking.is_none() && (entry.due || retry) {
                entry.asking = Some(ask(C::question(&entry.query)));
                entry.due = false;
                entry.retry_at = None;
            }
        }
    }

    /// Lands `reply` to the request in flight. An answer replaces the value only if it is newer;
    /// a request that a change overtook is asked again at once, whatever its reply.
    pub(crate) fn answer(&mut self, id: Id, reply: Reply<C::Answer, C::Refusal>, now: Time) {
        let Some(entry) = self.entries.iter_mut().find(|e| e.asking == Some(id)) else {
            return;
        };
        entry.asking = None;
        let stale = std::mem::take(&mut entry.stale);
        entry.due = stale;
        let retryable = match reply {
            Reply::Answer(answer) => {
                if entry.value.as_ref().is_none_or(|(shown, _)| *shown < id) {
                    entry.value = Some((id, answer));
                }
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
        entry.retry_at = (retryable && !stale).then(|| now.after(backoff(entry.failures)));
    }

    /// Asks every read `change` affects again (at once, or when the request in flight returns)
    /// and forgets the kept answers it affects. `next` is the id the next question will carry.
    pub(crate) fn changed(&mut self, change: &C::Change, next: Id) {
        self.recent.retain(|(query, _)| !C::affects(change, query));
        self.mark_due(|query| C::affects(change, query), next);
    }

    /// Asks every read again and forgets every kept answer.
    pub(crate) fn reconnected(&mut self, next: Id) {
        self.recent.clear();
        self.mark_due(|_| true, next);
    }

    fn mark_due(&mut self, affected: impl Fn(&C::Query) -> bool, next: Id) {
        for entry in self.entries.iter_mut().filter(|e| affected(&e.query)) {
            entry.changed = next;
            entry.failures = 0;
            entry.retry_at = None;
            if entry.asking.is_some() {
                entry.stale = true;
            } else {
                entry.due = true;
            }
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
