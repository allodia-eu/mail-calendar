//! The model's reads, written from the guarantees: one request in flight per query, a change
//! during it asks again when it returns, an answer never replaces a newer one, retries back off.

use super::toy::{Change, Query, Toy};
use crate::{Core, Id, Status, Time, wire::backoff};

#[derive(Clone, Debug)]
pub(crate) struct Need {
    pub(crate) query: Query,
    /// The id of the answer shown.
    pub(crate) value: Option<Id>,
    pub(crate) status: Status,
    pub(crate) asking: Option<Id>,
    stale: bool,
    due: bool,
    failures: u32,
    pub(crate) retry_at: Option<Time>,
}

#[derive(Default)]
pub(crate) struct Reads {
    pub(crate) needs: Vec<Need>,
    /// Newest first.
    recent: Vec<(Query, Id)>,
}

/// What a reply to a read does to it.
pub(crate) enum Got {
    Answer,
    Failed { retryable: bool },
}

impl Reads {
    /// Asks every read `change` affects again (all for `None`).
    pub(crate) fn changed(&mut self, change: Option<&Change>) {
        for need in &mut self.needs {
            if change.is_none_or(|c| Toy::affects(c, &need.query)) {
                if need.asking.is_some() {
                    need.stale = true;
                } else {
                    need.due = true;
                    need.failures = 0;
                    need.retry_at = None;
                }
            }
        }
    }

    /// The query whose request in flight is `id`.
    pub(crate) fn asking(&self, id: Id) -> Option<Query> {
        self.needs
            .iter()
            .find(|n| n.asking == Some(id))
            .map(|n| n.query.clone())
    }

    /// Lands a reply to `id`; returns the query whose value it became, if any.
    pub(crate) fn reply(&mut self, id: Id, got: &Got, now: Time) -> Option<Query> {
        let need = self.needs.iter_mut().find(|n| n.asking == Some(id))?;
        need.asking = None;
        let stale = std::mem::take(&mut need.stale);
        need.due = stale;
        match got {
            Got::Answer => {
                need.status = Status::Ready;
                need.failures = 0;
                if need.value.is_none_or(|shown| shown < id) {
                    need.value = Some(id);
                    return Some(need.query.clone());
                }
                None
            }
            Got::Failed { retryable } => {
                need.status = Status::Failed {
                    retryable: *retryable,
                };
                need.failures += 1;
                need.retry_at = (*retryable && !stale).then(|| now.after(backoff(need.failures)));
                None
            }
        }
    }

    /// Takes the needs to `wanted` and returns the queries to ask now, in order.
    pub(crate) fn reconcile(&mut self, wanted: &[Query], now: Time) -> Vec<Query> {
        let mut old = std::mem::take(&mut self.needs);
        for query in wanted {
            let need = if let Some(at) = old.iter().position(|n| n.query == *query) {
                old.remove(at)
            } else {
                let kept = self.recent.iter().position(|(q, _)| q == query);
                Need {
                    query: query.clone(),
                    value: kept.map(|at| self.recent.remove(at).1),
                    status: Status::Loading,
                    asking: None,
                    stale: false,
                    due: true,
                    failures: 0,
                    retry_at: None,
                }
            };
            self.needs.push(need);
        }
        for gone in old {
            if let Some(value) = gone.value {
                self.recent.insert(0, (gone.query, value));
            }
        }
        self.recent.truncate(16);
        let mut ask = Vec::new();
        for need in &mut self.needs {
            if need.asking.is_none() && (need.due || need.retry_at.is_some_and(|at| at <= now)) {
                ask.push(need.query.clone());
                need.due = false;
                need.retry_at = None;
            }
        }
        ask
    }

    /// Records the id a read was asked under.
    pub(crate) fn asked(&mut self, query: &Query, id: Id) {
        let need = self
            .needs
            .iter_mut()
            .find(|n| n.query == *query)
            .expect("asked for a need");
        need.asking = Some(id);
    }

    pub(crate) fn next_retry(&self) -> Option<Time> {
        self.needs.iter().filter_map(|n| n.retry_at).min()
    }
}
