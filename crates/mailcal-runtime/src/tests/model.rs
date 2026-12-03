//! A reference model of the guarantees, checked against the runtime after every event.
//!
//! Read answers carry the id they answer (`Rows([id])`), so the model can tell which request an
//! answer on screen came from.

use super::toy::{Answer, Change, Folder, Query, Question, Toy};
use crate::{Core, Id, Needs, Output, Reply, Status, testing::TestHost};

struct Write {
    ask: Id,
    item: u32,
    folder: Folder,
    /// The first id asked after the server accepted it.
    accepted: Option<Id>,
}

/// What the model knows about one query.
#[derive(Clone)]
struct Need {
    query: Query,
    /// Every question for it with an id below this was asked before it last entered the needs
    /// or before the latest change notice that affected it.
    fresh_from: Id,
}

enum Ask {
    Read(Query),
    Members { item: u32, generation: u32 },
    Write,
}

/// The model beside a [`TestHost`].
pub(crate) struct Model {
    /// The highest id asked so far.
    last: u64,
    asks: Vec<(Id, Ask)>,
    answered: Vec<Id>,
    needs: Vec<Need>,
    writes: Vec<Write>,
    notices: usize,
    /// Per archived item, the generation of its live task.
    tasks: Vec<(u32, u32)>,
    generations: u32,
    seen: usize,
    shown: Vec<super::toy::Snapshot>,
}

/// The id of the question a read answer came from.
fn asked_by(answer: &Answer) -> Option<Id> {
    match answer {
        Answer::Rows(rows) => rows.first().map(|id| Id::from_raw(u64::from(*id))),
        Answer::Folders(_) => None,
    }
}

fn needs_of(core: &Toy) -> Vec<Query> {
    let mut needs = Needs::new();
    core.needs(&mut needs);
    needs.into_queries()
}

impl Model {
    pub(crate) fn new(host: &TestHost<Toy>) -> Self {
        let mut model = Self {
            last: 0,
            asks: Vec::new(),
            answered: Vec::new(),
            needs: Vec::new(),
            writes: Vec::new(),
            notices: 0,
            tasks: Vec::new(),
            generations: 0,
            seen: 0,
            shown: Vec::new(),
        };
        model.after(host, None);
        model
    }

    fn next(&self) -> Id {
        Id::from_raw(self.last + 1)
    }

    /// Marks the reads `change` affects (all of them for `None`) as fresh only from now on.
    pub(crate) fn changed(&mut self, change: Option<Change>) {
        let next = self.next();
        for need in &mut self.needs {
            if change.is_none_or(|c| Toy::affects(&c, &need.query)) {
                need.fresh_from = next;
            }
        }
    }

    /// An archive task starts for `item`, replacing the one there was.
    pub(crate) fn archive(&mut self, item: u32) {
        self.generations += 1;
        self.tasks.retain(|(i, _)| *i != item);
        self.tasks.push((item, self.generations));
    }

    pub(crate) fn abort(&mut self, item: u32) {
        self.tasks.retain(|(i, _)| *i != item);
    }

    pub(crate) fn dismissed(&mut self) {
        self.notices -= 1;
    }

    /// The reply a test sends to `id`, chosen by `kind`, and what the model expects of it.
    pub(crate) fn reply(&mut self, id: Id, kind: u8) -> Reply<Answer, super::toy::Reason> {
        let ask = self
            .asks
            .iter()
            .find(|(asked, _)| *asked == id)
            .map(|(_, a)| a);
        let reply = match (ask, kind % 4) {
            (Some(Ask::Write), 0) => Reply::Accepted,
            (Some(Ask::Write), 1) => Reply::Refused(super::toy::Reason::Forbidden),
            (Some(Ask::Members { item, .. }), 0 | 1) => {
                Reply::Answer(Answer::Rows(vec![item + 10]))
            }
            (_, 2) => Reply::Failed { retryable: true },
            (_, 3) => Reply::Failed { retryable: false },
            _ => Reply::Answer(Answer::Rows(vec![u32::try_from(id.get()).unwrap()])),
        };
        self.expect_reply(id, &reply);
        self.answered.push(id);
        reply
    }

    fn expect_reply(&mut self, id: Id, reply: &Reply<Answer, super::toy::Reason>) {
        if self.answered.contains(&id) {
            return;
        }
        let next = self.next();
        match self
            .asks
            .iter()
            .find(|(asked, _)| *asked == id)
            .map(|(_, a)| a)
        {
            Some(Ask::Write) => {
                let Some(at) = self.writes.iter().position(|w| w.ask == id) else {
                    return;
                };
                match reply {
                    Reply::Accepted => {
                        self.writes[at].accepted = Some(next);
                        let folder = self.writes[at].folder;
                        self.changed(Some(Change::Folder(folder)));
                    }
                    Reply::Refused(_) => {
                        self.writes.remove(at);
                        self.notices += 1;
                    }
                    Reply::Failed { .. } | Reply::Answer(_) => {
                        let folder = self.writes.remove(at).folder;
                        self.changed(Some(Change::Folder(folder)));
                    }
                }
            }
            Some(Ask::Members { item, generation }) => {
                let live = self.tasks.contains(&(*item, *generation));
                if live {
                    let item = *item;
                    self.tasks.retain(|(i, _)| *i != item);
                    self.seen += 1;
                }
            }
            Some(Ask::Read(_)) | None => {}
        }
    }

    /// The latest question asked for `query`.
    fn latest(&self, query: &Query) -> Option<Id> {
        self.asks
            .iter()
            .filter(|(_, ask)| matches!(ask, Ask::Read(q) if q == query))
            .map(|(id, _)| *id)
            .max()
    }

    /// Checks `output`, the result of the event just sent, and every guarantee after it.
    pub(crate) fn after(&mut self, host: &TestHost<Toy>, answered: Option<Id>) {
        let output = host.last();
        self.check_ids(output);
        let next = self.next();
        let wanted = needs_of(host.core());
        self.needs.retain(|n| wanted.contains(&n.query));
        for query in &wanted {
            if !self.needs.iter().any(|n| n.query == *query) {
                self.needs.push(Need {
                    query: query.clone(),
                    fresh_from: next,
                });
            }
        }
        self.record(output);
        if let Some(id) = answered {
            self.check_landing(host, id);
        }
        self.check_reads(host);
        self.check_writes(host);
        self.check_tasks(host);
        self.check_surfaces(host, output);
    }

    /// Ids only rise, one by one, and are never reused.
    fn check_ids(&self, output: &Output<Toy>) {
        let ids: Vec<u64> = output.asked.iter().map(|a| a.id.get()).collect();
        let expected: Vec<u64> = (self.last + 1..=self.last + ids.len() as u64).collect();
        assert_eq!(ids, expected, "ids rise one by one");
    }

    fn record(&mut self, output: &Output<Toy>) {
        let mut batch = Vec::new();
        for asked in &output.asked {
            self.last = asked.id.get();
            let ask = match &asked.question {
                Question::Folders => Ask::Read(Query::Folders),
                Question::Page(folder) => Ask::Read(Query::Page(*folder)),
                Question::Members(item) => {
                    let (_, generation) = *self
                        .tasks
                        .iter()
                        .find(|(i, _)| i == item)
                        .expect("only a live task asks");
                    Ask::Members {
                        item: *item,
                        generation,
                    }
                }
                Question::Move { item, from } => {
                    self.writes.push(Write {
                        ask: asked.id,
                        item: *item,
                        folder: *from,
                        accepted: None,
                    });
                    Ask::Write
                }
            };
            if let Ask::Read(query) = &ask {
                assert!(!batch.contains(query), "one question per query per batch");
                assert!(
                    self.needs.iter().any(|n| n.query == *query),
                    "only a needed query is asked: {query:?}"
                );
                batch.push(query.clone());
            }
            self.asks.push((asked.id, ask));
        }
    }

    /// An answer lands exactly when it answers the latest question of a needed query, asked
    /// after the query entered the needs and after the latest change that affected it.
    fn check_landing(&self, host: &TestHost<Toy>, id: Id) {
        let Some((_, Ask::Read(query))) = self.asks.iter().find(|(asked, _)| *asked == id) else {
            return;
        };
        if self.answered.iter().filter(|a| **a == id).count() > 1 {
            return; // a second reply to one question: ignored, as `check_reads` shows
        }
        let expected = self.latest(query) == Some(id)
            && self
                .needs
                .iter()
                .any(|n| n.query == *query && id >= n.fresh_from);
        let data = host.data();
        let landed = data.read(query).is_some_and(|read| {
            read.value == Some(&Answer::Rows(vec![u32::try_from(id.get()).unwrap()]))
        });
        let failed = data
            .read(query)
            .is_some_and(|read| matches!(read.status, Status::Failed { .. }));
        if !(landed || failed && expected) {
            assert!(!expected, "answer {id} to {query:?} should have landed");
        } else if landed {
            assert!(
                expected,
                "answer {id} to {query:?} should have been dropped"
            );
        }
    }

    /// Every needed query is asked after its latest change and is waiting, answered, or failed
    /// with a retry planned; nothing else is cached.
    fn check_reads(&self, host: &TestHost<Toy>) {
        let data = host.data();
        for need in &self.needs {
            let latest = self.latest(&need.query).expect("a need is asked");
            assert!(latest >= need.fresh_from, "{:?} asked again", need.query);
            let read = data.read(&need.query).expect("a need is held");
            if !self.answered.contains(&latest) {
                continue;
            }
            match read.status {
                Status::Ready => assert_eq!(
                    read.value,
                    Some(&Answer::Rows(vec![u32::try_from(latest.get()).unwrap()]))
                ),
                Status::Failed { retryable } => {
                    assert!(!retryable || host.wake_at().is_some(), "a retry is planned");
                }
                Status::Loading => panic!("{:?} answered but loading", need.query),
            }
        }
        for query in [
            Query::Folders,
            Query::Page(Folder(0)),
            Query::Page(Folder(1)),
        ] {
            if !self.needs.iter().any(|n| n.query == query) {
                assert!(data.read(&query).is_none(), "{query:?} is not needed");
            }
        }
        let waiting = self
            .needs
            .iter()
            .filter(|n| {
                !self
                    .answered
                    .contains(&self.latest(&n.query).expect("asked"))
            })
            .count();
        assert_eq!(host.runtime().awaiting().0, waiting, "reads awaited");
    }

    /// The overlays shown are those of writes not refused, not failed, and not yet seen by every
    /// read they affect since their acceptance.
    fn check_writes(&mut self, host: &TestHost<Toy>) {
        let data = host.data();
        let fresh = |query: &Query, since: Id| {
            data.read(query)
                .and_then(|read| read.value)
                .and_then(asked_by)
                .is_some_and(|id| id >= since)
        };
        self.writes.retain(|w| {
            let Some(since) = w.accepted else {
                return true;
            };
            let change = Change::Folder(w.folder);
            !self
                .needs
                .iter()
                .all(|n| !Toy::affects(&change, &n.query) || fresh(&n.query, since))
        });
        let shown: Vec<u32> = data.overlays().map(|h| h.0).collect();
        let expected: Vec<u32> = self.writes.iter().map(|w| w.item).collect();
        assert_eq!(shown, expected, "overlays");
        assert_eq!(data.notices().count(), self.notices, "notices");
    }

    /// A task's answer lands only while the task is live; an aborted task leaves no entry.
    fn check_tasks(&mut self, host: &TestHost<Toy>) {
        assert_eq!(host.core().seen.len(), self.seen, "tasks resumed");
        let (_, pending, live) = host.runtime().awaiting();
        assert_eq!(live, self.tasks.len(), "live tasks");
        assert_eq!(
            pending,
            self.tasks.len(),
            "each live task awaits one question"
        );
    }

    /// A surface is announced exactly when its snapshot changed.
    fn check_surfaces(&mut self, host: &TestHost<Toy>, output: &Output<Toy>) {
        let mut shown = Vec::new();
        for (at, surface) in Toy::SURFACES.iter().enumerate() {
            let now = host.core().snapshot(*surface, &host.data());
            assert_eq!(host.snapshot(*surface), &now, "the snapshot is current");
            let changed = self.shown.get(at) != Some(&now);
            assert_eq!(
                output.changed.contains(surface),
                changed,
                "{surface:?} announced"
            );
            shown.push(now);
        }
        self.shown = shown;
    }
}
