//! A reference model of the guarantees, checked against the runtime after every event.
//!
//! A read's answer carries the id of its question first (`Rows([id, items...])`), so the model
//! can tell which request the data on screen came from. Overlays are tracked from the history of
//! events (which writes and tasks live, which answers landed after an acceptance), not from the
//! runtime's state.

use super::{
    model_reads::{Got, Reads},
    toy::{Answer, Change, Folder, Query, Question, Reason, Snapshot, Surface, Toy},
};
use crate::{Core, Id, Needs, Output, Read, Reply, Time, testing::TestHost};

/// Items a page lists besides its id.
pub(crate) const ITEMS: [u32; 4] = [1001, 1002, 1003, 1004];

#[derive(Clone, Copy, Debug)]
pub(crate) enum JobKind {
    /// Asks this many questions at once, then notes its key.
    Join(u8),
    /// Asks two, takes the first reply, notes its key.
    Race,
    /// Asks one, notes its key and starts a `Join(2)` under its key plus ten.
    Nested,
    /// Hides an item from the start, asks one, moves the item out of the selected folder (the
    /// write takes the overlay over), asks another, notes its key.
    Hold(u32),
}

struct Job {
    key: u8,
    generation: u32,
    kind: JobKind,
    waiting: Vec<Id>,
    /// The replies it took so far.
    step: u8,
    /// The item its own overlay hides.
    hiding: Option<u32>,
}

struct Archive {
    item: u32,
    generation: u32,
}

struct Write {
    ask: Id,
    item: u32,
    folder: Folder,
    /// The first id asked after the server accepted it.
    accepted: Option<Id>,
    /// The affected queries that have shown an answer asked after the acceptance.
    seen_fresh: Vec<Query>,
}

enum Ask {
    Read,
    Members { item: u32, generation: u32 },
    Part { key: u8, generation: u32 },
    Write,
}

/// The model beside a [`TestHost`].
pub(crate) struct Model {
    last: u64,
    asks: Vec<(Id, Ask)>,
    answered: Vec<Id>,
    reads: Reads,
    writes: Vec<Write>,
    notices: usize,
    archives: Vec<Archive>,
    jobs: Vec<Job>,
    generations: u32,
    seen: usize,
    notes: Vec<u32>,
    timer: Option<Time>,
    searched: usize,
    shown: Vec<Snapshot>,
}

fn needs_of(core: &Toy) -> Vec<Query> {
    let mut needs = Needs::new();
    core.needs(&mut needs);
    needs.into_queries()
}

/// The id of the question a read's answer came from.
fn asked_by(answer: &Answer) -> Option<Id> {
    match answer {
        Answer::Rows(rows) => rows.first().map(|id| Id::from_raw(u64::from(*id))),
        Answer::Folders(_) => None,
    }
}

impl Model {
    pub(crate) fn new(host: &TestHost<Toy>) -> Self {
        let mut model = Self {
            last: 0,
            asks: Vec::new(),
            answered: Vec::new(),
            reads: Reads::default(),
            writes: Vec::new(),
            notices: 0,
            archives: Vec::new(),
            jobs: Vec::new(),
            generations: 0,
            seen: 0,
            notes: Vec::new(),
            timer: None,
            searched: 0,
            shown: Vec::new(),
        };
        model.after(host);
        model
    }

    fn next(&self) -> Id {
        Id::from_raw(self.last + 1)
    }

    /// An event is about to be sent at `now`: the timer fires if due.
    pub(crate) fn before(&mut self, now: Time) {
        if self.timer.is_some_and(|at| at <= now) {
            self.timer = None;
            self.searched += 1;
        }
    }

    pub(crate) fn typed(&mut self, now: Time) {
        self.timer = Some(now.after(super::toy::PAUSE));
    }

    pub(crate) fn changed(&mut self, change: Option<&Change>) {
        self.reads.changed(change);
    }

    pub(crate) fn archive(&mut self, item: u32) {
        self.generations += 1;
        self.archives.retain(|a| a.item != item);
        self.archives.push(Archive {
            item,
            generation: self.generations,
        });
    }

    pub(crate) fn abort_archive(&mut self, item: u32) {
        self.archives.retain(|a| a.item != item);
    }

    pub(crate) fn job(&mut self, key: u8, kind: JobKind) {
        self.generations += 1;
        self.jobs.retain(|j| j.key != key);
        self.jobs.push(Job {
            key,
            generation: self.generations,
            kind,
            waiting: Vec::new(),
            step: 0,
            hiding: match kind {
                JobKind::Hold(item) => Some(item),
                _ => None,
            },
        });
    }

    pub(crate) fn abort_job(&mut self, key: u8) {
        self.jobs.retain(|j| j.key != key);
    }

    pub(crate) fn dismissed(&mut self) {
        self.notices -= 1;
    }

    /// The reply a test sends to `id`, chosen by `kind` (wrong kinds included), applied to the
    /// model.
    pub(crate) fn reply(
        &mut self,
        id: Id,
        kind: u8,
        now: Time,
        selected: Option<Folder>,
    ) -> Reply<Answer, Reason> {
        let raw = u32::try_from(id.get()).unwrap_or(u32::MAX);
        let ask = self.asks.iter().find(|(a, _)| *a == id).map(|(_, a)| a);
        let data = match ask {
            Some(Ask::Read) => {
                let mut rows = vec![raw];
                rows.extend(ITEMS);
                Answer::Rows(rows)
            }
            Some(Ask::Members { item, .. }) => Answer::Rows(vec![*item, item + 2]),
            _ => Answer::Rows(Vec::new()),
        };
        let reply = match kind % 6 {
            1 => Reply::Accepted,
            2 => Reply::Refused(Reason::Forbidden),
            3 => Reply::Failed { retryable: true },
            4 => Reply::Failed { retryable: false },
            _ => Reply::Answer(data),
        };
        if !self.answered.contains(&id) {
            self.apply(id, &reply, now, selected);
        }
        self.answered.push(id);
        reply
    }

    fn apply(
        &mut self,
        id: Id,
        reply: &Reply<Answer, Reason>,
        now: Time,
        selected: Option<Folder>,
    ) {
        let next = self.next();
        if self.reads.asking(id).is_some() {
            let got = match reply {
                Reply::Answer(_) => Got::Answer,
                Reply::Failed { retryable } => Got::Failed {
                    retryable: *retryable,
                },
                Reply::Accepted | Reply::Refused(_) => Got::Failed { retryable: false },
            };
            if let Some(query) = self.reads.reply(id, &got, now) {
                for write in &mut self.writes {
                    if write.accepted.is_some_and(|since| id >= since) {
                        write.seen_fresh.push(query.clone());
                    }
                }
            }
            return;
        }
        match self.asks.iter().find(|(a, _)| *a == id).map(|(_, a)| a) {
            Some(Ask::Write) => {
                let Some(at) = self
                    .writes
                    .iter()
                    .position(|w| w.ask == id && w.accepted.is_none())
                else {
                    return;
                };
                let folder = self.writes[at].folder;
                match reply {
                    Reply::Accepted => self.writes[at].accepted = Some(next),
                    Reply::Refused(_) | Reply::Failed { .. } | Reply::Answer(_) => {
                        self.writes.remove(at);
                        self.notices += 1; // every write of the toy says both
                    }
                }
                if !matches!(reply, Reply::Refused(_)) {
                    self.reads.changed(Some(&Change::Folder(folder)));
                }
            }
            Some(Ask::Members { item, generation }) => {
                let (item, generation) = (*item, *generation);
                if self
                    .archives
                    .iter()
                    .any(|a| a.item == item && a.generation == generation)
                {
                    self.archives.retain(|a| a.item != item);
                    self.seen += 1;
                }
            }
            Some(Ask::Part { key, generation }) => {
                let (key, generation) = (*key, *generation);
                let Some(at) = self
                    .jobs
                    .iter()
                    .position(|j| j.key == key && j.generation == generation)
                else {
                    return;
                };
                let job = &mut self.jobs[at];
                if !job.waiting.contains(&id) {
                    return;
                }
                job.waiting.retain(|w| *w != id);
                job.step += 1;
                let kind = job.kind;
                if matches!(kind, JobKind::Join(_)) && !job.waiting.is_empty() {
                    return;
                }
                if matches!(kind, JobKind::Hold(_)) && job.step == 1 {
                    if selected.is_some() {
                        job.hiding = None; // its write took over
                    }
                    return;
                }
                self.jobs.remove(at);
                self.notes.push(u32::from(key));
                if matches!(kind, JobKind::Nested) {
                    self.job(key + 10, JobKind::Join(2));
                }
            }
            Some(Ask::Read) | None => {}
        }
    }

    /// Checks the event just sent and every guarantee after it.
    pub(crate) fn after(&mut self, host: &TestHost<Toy>) {
        let output = host.last();
        let ids: Vec<u64> = output.asked.iter().map(|a| a.id.get()).collect();
        let expected: Vec<u64> = (self.last + 1..=self.last + ids.len() as u64).collect();
        assert_eq!(ids, expected, "ids rise one by one, never reused");
        assert_eq!(output.evicted, [], "no task is evicted");
        let mut reads = Vec::new();
        for asked in &output.asked {
            self.last = asked.id.get();
            let ask = match &asked.question {
                Question::Folders => Some(Query::Folders),
                Question::Page(folder) => Some(Query::Page(*folder)),
                _ => None,
            };
            if let Some(query) = ask {
                reads.push((query, asked.id));
                self.asks.push((asked.id, Ask::Read));
                continue;
            }
            assert!(reads.is_empty(), "reads are asked last: {output:?}");
            let ask = self.record(asked.id, &asked.question);
            self.asks.push((asked.id, ask));
        }
        let now = host.now();
        let expected = self.reads.reconcile(&needs_of(host.core()), now);
        let asked: Vec<Query> = reads.iter().map(|(q, _)| q.clone()).collect();
        assert_eq!(asked, expected, "the reads asked");
        for (query, id) in &reads {
            self.reads.asked(query, *id);
        }
        self.retire();
        self.check(host, output);
    }

    fn record(&mut self, id: Id, question: &Question) -> Ask {
        match question {
            Question::Move { item, from } => {
                self.writes.push(Write {
                    ask: id,
                    item: *item,
                    folder: *from,
                    accepted: None,
                    seen_fresh: Vec::new(),
                });
                Ask::Write
            }
            Question::Members(item) => {
                let archive = self
                    .archives
                    .iter()
                    .find(|a| a.item == *item)
                    .expect("only a live task asks");
                Ask::Members {
                    item: *item,
                    generation: archive.generation,
                }
            }
            Question::Part(key, _) => {
                let job = self
                    .jobs
                    .iter_mut()
                    .find(|j| j.key == *key)
                    .expect("only a live task asks");
                job.waiting.push(id);
                Ask::Part {
                    key: *key,
                    generation: job.generation,
                }
            }
            Question::Folders | Question::Page(_) => unreachable!(),
        }
    }

    /// An accepted write goes once every needed read it affects has shown an answer asked after
    /// the acceptance.
    fn retire(&mut self) {
        let needs: Vec<Query> = self.reads.needs.iter().map(|n| n.query.clone()).collect();
        self.writes.retain(|w| {
            w.accepted.is_none()
                || needs.iter().any(|q| {
                    Toy::affects(&Change::Folder(w.folder), q) && !w.seen_fresh.contains(q)
                })
        });
    }

    fn check(&mut self, host: &TestHost<Toy>, output: &Output<Toy>) {
        let data = host.data();
        for need in &self.reads.needs {
            let read = data.read(&need.query).expect("a need is held");
            let shown = read.value.and_then(asked_by);
            let expected = Read {
                status: need.status,
                value: read.value.filter(|_| need.value.is_some()),
                asking: need.asking.is_some(),
            };
            assert_eq!(read, expected, "{:?}", need.query);
            assert_eq!(
                shown, need.value,
                "{:?} shows the latest answer",
                need.query
            );
        }
        for folder in 0..3 {
            for query in [Query::Folders, Query::Page(Folder(folder))] {
                if !self.reads.needs.iter().any(|n| n.query == query) {
                    assert!(data.read(&query).is_none(), "{query:?} is not needed");
                }
            }
        }
        let wake_at = [self.timer, self.reads.next_retry()]
            .into_iter()
            .flatten()
            .min();
        assert_eq!(host.wake_at(), wake_at, "the wake-up");

        // What the person sees: the overlays of live writes and of live tasks that hold one.
        let mut hidden: Vec<u32> = self.writes.iter().map(|w| w.item).collect();
        hidden.extend(self.archives.iter().map(|a| a.item));
        hidden.extend(self.jobs.iter().filter_map(|j| j.hiding));
        hidden.sort_unstable();
        let mut overlays: Vec<u32> = data.overlays().map(|h| h.0).collect();
        overlays.sort_unstable();
        assert_eq!(
            overlays, hidden,
            "no overlay outlives its task or write, none is missing"
        );
        if let Snapshot::List(Some(list)) = host.snapshot(Surface::List)
            && let Some(Answer::Rows(rows)) =
                data.read(&Query::Page(list.folder)).and_then(|r| r.value)
        {
            let visible: Vec<u32> = rows
                .iter()
                .copied()
                .filter(|r| !hidden.contains(r))
                .collect();
            assert_eq!(list.rows, visible, "the list hides exactly what is pending");
        }
        assert_eq!(data.notices().count(), self.notices, "notices");

        let core = host.core();
        assert_eq!(core.seen.len(), self.seen, "archive tasks resumed");
        assert_eq!(core.notes, self.notes, "jobs finished");
        assert_eq!(core.searched.len(), self.searched, "timers fired");
        let waiting =
            self.archives.len() + self.jobs.iter().map(|j| j.waiting.len()).sum::<usize>();
        let reads_waiting = self
            .reads
            .needs
            .iter()
            .filter(|n| n.asking.is_some())
            .count();
        assert_eq!(
            host.runtime().awaiting(),
            (
                reads_waiting,
                waiting,
                self.archives.len() + self.jobs.len()
            ),
            "requests and tasks the runtime awaits"
        );

        let mut shown = Vec::new();
        for (at, surface) in Toy::SURFACES.iter().enumerate() {
            let now = core.snapshot(*surface, &data);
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
