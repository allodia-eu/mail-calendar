//! What the guarantees say about reads, as a history: every ask, reply and change, per query,
//! and what may be shown for it. Nothing here mirrors how the runtime keeps its state.

use super::toy::{Answer, Change, Query, Toy};
use crate::{Core, Id, Read, Status, Time, testing::TestHost, wire::backoff};

/// The id of the question a read's answer came from: the toy's answers carry it first.
pub(crate) fn asked_by(answer: &Answer) -> Option<Id> {
    match answer {
        Answer::Rows(rows) => rows.first().map(|id| Id::from_raw(u64::from(*id))),
        Answer::Folders(_) => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Got {
    Data,
    Failed { retryable: bool },
}

struct Ask {
    id: Id,
    query: Query,
    /// The stint of the query it was asked in.
    stint: u32,
    /// The reply, if one came while its stint was current: the event and the time.
    landed: Option<(Got, u64, Time)>,
    replied: bool,
}

/// A stretch of events during which a query is needed.
struct Stint {
    query: Query,
    number: u32,
    /// The first id asked after it began.
    from: Id,
    /// The event it began in.
    event: u64,
}

struct Mark {
    /// `None` for a reconnect, which affects everything.
    change: Option<Change>,
    /// The first id asked after it.
    from: Id,
    event: u64,
}

#[derive(Default)]
pub(crate) struct Reads {
    asks: Vec<Ask>,
    stints: Vec<Stint>,
    stint_count: u32,
    marks: Vec<Mark>,
}

impl Reads {
    pub(crate) fn needed(&self) -> impl Iterator<Item = &Query> {
        self.stints.iter().map(|s| &s.query)
    }

    pub(crate) fn changed(&mut self, change: Option<Change>, from: Id, event: u64) {
        self.marks.push(Mark {
            change,
            from,
            event,
        });
    }

    /// Whether `id` is a read's question.
    pub(crate) fn owns(&self, id: Id) -> bool {
        self.asks.iter().any(|a| a.id == id)
    }

    pub(crate) fn reply(&mut self, id: Id, got: Got, event: u64, now: Time) {
        let current: Vec<u32> = self.stints.iter().map(|s| s.number).collect();
        let Some(ask) = self.asks.iter_mut().find(|a| a.id == id && !a.replied) else {
            return;
        };
        ask.replied = true;
        if current.contains(&ask.stint) {
            ask.landed = Some((got, event, now));
        }
    }

    /// The needs after an event; `from` is the first id the event asked.
    pub(crate) fn needs(&mut self, wanted: &[Query], from: Id, event: u64) {
        self.stints.retain(|s| wanted.contains(&s.query));
        for query in wanted {
            if !self.stints.iter().any(|s| s.query == *query) {
                self.stint_count += 1;
                self.stints.push(Stint {
                    query: query.clone(),
                    number: self.stint_count,
                    from,
                    event,
                });
            }
        }
    }

    /// Records the reads an event asked, in order.
    pub(crate) fn asked(&mut self, asked: &[(Query, Id)]) {
        let mut seen = Vec::new();
        for (query, id) in asked {
            assert!(!seen.contains(query), "one question per query per batch");
            seen.push(query.clone());
            let stint = self
                .stints
                .iter()
                .find(|s| s.query == *query)
                .unwrap_or_else(|| panic!("only a needed query is asked: {query:?}"));
            self.asks.push(Ask {
                id: *id,
                query: query.clone(),
                stint: stint.number,
                landed: None,
                replied: false,
            });
        }
    }

    fn last_change(&self, query: &Query) -> Option<&Mark> {
        self.marks
            .iter()
            .filter(|m| m.change.is_none_or(|c| Toy::affects(&c, query)))
            .max_by_key(|m| m.from)
    }

    /// Checks every needed read against the guarantees; returns the retries due.
    pub(crate) fn check(&self, host: &TestHost<super::toy::Toy>) -> Vec<Time> {
        let data = host.data();
        let mut retries = Vec::new();
        for stint in &self.stints {
            let query = &stint.query;
            let read = data.read(query).expect("a needed query is held");
            let asks: Vec<&Ask> = self
                .asks
                .iter()
                .filter(|a| a.query == *query && a.stint == stint.number)
                .collect();
            let in_flight: Vec<&&Ask> = asks.iter().filter(|a| !a.replied).collect();
            assert!(in_flight.len() <= 1, "{query:?}: one request in flight");
            assert_eq!(read.asking, in_flight.len() == 1, "{query:?}: asking");

            // A read asked before a change is asked again: at once, or when it returns.
            let change = self.last_change(query);
            let fresh_from = change.map_or(stint.from, |m| m.from.max(stint.from));
            if in_flight.is_empty() {
                let latest = asks.iter().map(|a| a.id).max();
                assert!(
                    latest.is_some_and(|id| id >= fresh_from),
                    "{query:?} is asked again after the latest change"
                );
            }

            let mut landed: Vec<(&Ask, Got, u64, Time)> = asks
                .iter()
                .filter_map(|a| a.landed.map(|(got, event, at)| (*a, got, event, at)))
                .collect();
            landed.sort_by_key(|(_, _, event, _)| *event);
            let status = match landed.last() {
                None => Status::Loading,
                Some((_, Got::Data, ..)) => Status::Ready,
                Some((_, Got::Failed { retryable }, ..)) => Status::Failed {
                    retryable: *retryable,
                },
            };
            assert_eq!(read.status, status, "{query:?}: status");

            // An answer never replaces a newer one. A kept one comes back only if no change came
            // between its question and the query's return; once back, it is shown like any other
            // until a newer answer lands.
            let newest = landed
                .iter()
                .filter(|(_, got, ..)| *got == Got::Data)
                .map(|(a, ..)| a.id)
                .max();
            let shown = newest.or_else(|| {
                self.kept(query, stint.number).filter(|kept| {
                    !self.marks.iter().any(|m| {
                        m.change.is_none_or(|c| Toy::affects(&c, query))
                            && m.from > *kept
                            && m.event <= stint.event
                    })
                })
            });
            assert_eq!(
                read.value.and_then(asked_by),
                shown,
                "{query:?}: the value shown"
            );

            if read.status == (Status::Failed { retryable: true }) && in_flight.is_empty() {
                let reset = landed
                    .iter()
                    .filter(|(_, got, ..)| *got == Got::Data)
                    .map(|(_, _, event, _)| *event)
                    .chain(change.map(|m| m.event))
                    .max()
                    .unwrap_or(0);
                let failures: Vec<Time> = landed
                    .iter()
                    .filter(|(_, got, event, _)| *got != Got::Data && *event > reset)
                    .map(|(.., at)| *at)
                    .collect();
                let count = u32::try_from(failures.len()).unwrap();
                let at = failures.last().unwrap().after(backoff(count));
                assert!(at > host.now(), "{query:?}: a retry due is asked");
                retries.push(at);
            }
        }
        for query in [Query::Folders]
            .into_iter()
            .chain((0..3).map(|f| Query::Page(super::toy::Folder(f))))
        {
            if !self.stints.iter().any(|s| s.query == query) {
                assert_eq!(
                    data.read(&query),
                    None::<Read<'_, Answer>>,
                    "{query:?} is not needed"
                );
            }
        }
        retries
    }

    /// The newest answer that landed for `query` before stint `number`.
    fn kept(&self, query: &Query, number: u32) -> Option<Id> {
        self.asks
            .iter()
            .filter(|a| a.query == *query && a.stint < number)
            .filter(|a| matches!(a.landed, Some((Got::Data, ..))))
            .map(|a| a.id)
            .max()
    }

    /// The id of the answer shown for `query`, if needed.
    pub(crate) fn shown(host: &TestHost<Toy>, query: &Query) -> Option<Id> {
        host.data()
            .read(query)
            .and_then(|r| r.value)
            .and_then(asked_by)
    }
}
