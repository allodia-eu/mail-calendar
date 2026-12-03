//! A reference model of the guarantees, checked against the runtime after every event. Reads
//! are in `model_reads`, writes and overlays in `model_writes`; this holds tasks, the timer, ids
//! and surfaces.

use super::{
    model_reads::{Got, Reads},
    model_writes::{Owner, Settles, Writes},
    toy::{Answer, Change, Folder, Query, Question, Reason, Snapshot, Toy},
};
use crate::{Core, Id, Needs, Reply, Time, testing::TestHost};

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
    replies: u8,
}

enum Ask {
    Members { item: u32, generation: u32 },
    Part { key: u8, generation: u32 },
}

/// The model beside a [`TestHost`].
pub(crate) struct Model {
    last: u64,
    event: u64,
    asks: Vec<(Id, Ask)>,
    answered: Vec<Id>,
    reads: Reads,
    writes: Writes,
    archives: Vec<(u32, u32)>,
    jobs: Vec<Job>,
    generations: u32,
    /// The task that resumed in this event, whose writes may take its overlay over.
    resumed: Option<Owner>,
    /// The tasks that ended in this event.
    ended: Vec<Owner>,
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

impl Model {
    pub(crate) fn new(host: &TestHost<Toy>) -> Self {
        let mut model = Self {
            last: 0,
            event: 0,
            asks: Vec::new(),
            answered: Vec::new(),
            reads: Reads::default(),
            writes: Writes::default(),
            archives: Vec::new(),
            jobs: Vec::new(),
            generations: 0,
            resumed: None,
            ended: Vec::new(),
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
        self.event += 1;
        if self.timer.is_some_and(|at| at <= now) {
            self.timer = None;
            self.searched += 1;
        }
    }

    pub(crate) fn typed(&mut self, now: Time) {
        self.timer = Some(now.after(super::toy::PAUSE));
    }

    pub(crate) fn changed(&mut self, change: Option<Change>) {
        self.reads.changed(change, self.next(), self.event);
    }

    pub(crate) fn archive(&mut self, item: u32) {
        self.abort_archive(item);
        self.generations += 1;
        self.archives.push((item, self.generations));
        self.writes
            .hold(Owner::Archive(item, self.generations), item);
    }

    pub(crate) fn abort_archive(&mut self, item: u32) {
        for (i, generation) in self.archives.extract_if(.., |(i, _)| *i == item) {
            self.writes.release(Owner::Archive(i, generation));
        }
    }

    pub(crate) fn job(&mut self, key: u8, kind: JobKind) {
        self.abort_job(key);
        self.generations += 1;
        self.jobs.push(Job {
            key,
            generation: self.generations,
            kind,
            waiting: Vec::new(),
            replies: 0,
        });
        if let JobKind::Hold(item) = kind {
            self.writes.hold(Owner::Job(key, self.generations), item);
        }
    }

    pub(crate) fn abort_job(&mut self, key: u8) {
        for job in self.jobs.extract_if(.., |j| j.key == key) {
            self.writes.release(Owner::Job(job.key, job.generation));
        }
    }

    pub(crate) fn dismissed(&mut self) {
        self.writes.notices -= 1;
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
        let members = self.asks.iter().find_map(|(a, ask)| match ask {
            Ask::Members { item, .. } if *a == id => Some(*item),
            _ => None,
        });
        let data = if self.reads.owns(id) {
            let mut rows = vec![u32::try_from(id.get()).unwrap_or(u32::MAX)];
            rows.extend(ITEMS);
            Answer::Rows(rows)
        } else if let Some(item) = members {
            Answer::Rows(vec![item, item + 2])
        } else {
            Answer::Rows(Vec::new())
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
        if self.reads.owns(id) {
            let got = match reply {
                Reply::Answer(_) => Got::Data,
                Reply::Failed { retryable } => Got::Failed {
                    retryable: *retryable,
                },
                Reply::Accepted | Reply::Refused(_) => Got::Failed { retryable: false },
            };
            self.reads.reply(id, got, self.event, now);
            return;
        }
        if self.writes.owns(id) {
            let settles = match reply {
                Reply::Accepted => Settles::Accepted,
                Reply::Refused(_) => Settles::Refused,
                Reply::Failed { .. } | Reply::Answer(_) => Settles::Failed,
            };
            if let Some(folder) = self.writes.reply(id, &settles, self.next()) {
                self.changed(Some(Change::Folder(folder)));
            }
            return;
        }
        match self.asks.iter().find(|(a, _)| *a == id).map(|(_, a)| a) {
            Some(Ask::Members { item, generation }) => {
                let (item, generation) = (*item, *generation);
                if self.archives.contains(&(item, generation)) {
                    self.archives.retain(|a| *a != (item, generation));
                    self.seen += 1;
                    self.resumed = Some(Owner::Archive(item, generation));
                    self.ended.push(Owner::Archive(item, generation));
                }
            }
            Some(Ask::Part { key, generation }) => {
                let (key, generation) = (*key, *generation);
                self.part(id, key, generation, selected);
            }
            None => {}
        }
    }

    fn part(&mut self, id: Id, key: u8, generation: u32, selected: Option<Folder>) {
        let Some(at) = self
            .jobs
            .iter()
            .position(|j| j.key == key && j.generation == generation && j.waiting.contains(&id))
        else {
            return;
        };
        let job = &mut self.jobs[at];
        job.waiting.retain(|w| *w != id);
        job.replies += 1;
        let owner = Owner::Job(key, generation);
        match job.kind {
            JobKind::Join(_) if !job.waiting.is_empty() => return,
            JobKind::Hold(_) if job.replies == 1 => {
                if selected.is_some() {
                    self.resumed = Some(owner);
                }
                return;
            }
            _ => {}
        }
        let kind = job.kind;
        self.jobs.remove(at);
        self.ended.push(owner);
        self.notes.push(u32::from(key));
        if matches!(kind, JobKind::Nested) {
            self.job(key + 10, JobKind::Join(2));
        }
    }

    /// Checks the event just sent and every guarantee after it.
    pub(crate) fn after(&mut self, host: &TestHost<Toy>) {
        let output = host.last();
        let ids: Vec<u64> = output.asked.iter().map(|a| a.id.get()).collect();
        let expected: Vec<u64> = (self.last + 1..=self.last + ids.len() as u64).collect();
        assert_eq!(ids, expected, "ids rise one by one, never reused");
        assert_eq!(output.evicted, [], "no task is evicted");
        let from = self.next();
        let mut reads = Vec::new();
        for asked in &output.asked {
            self.last = asked.id.get();
            match &asked.question {
                Question::Folders => reads.push((Query::Folders, asked.id)),
                Question::Page(folder) => reads.push((Query::Page(*folder), asked.id)),
                Question::Move { item, from } => {
                    assert!(reads.is_empty(), "reads are asked last: {output:?}");
                    self.writes.write(asked.id, *item, *from, self.resumed);
                }
                Question::Members(item) => {
                    let (_, generation) = *self
                        .archives
                        .iter()
                        .find(|(i, _)| i == item)
                        .expect("only a live task asks");
                    self.asks.push((
                        asked.id,
                        Ask::Members {
                            item: *item,
                            generation,
                        },
                    ));
                }
                Question::Part(key, _) => {
                    let job = self
                        .jobs
                        .iter_mut()
                        .find(|j| j.key == *key)
                        .expect("only a live task asks");
                    job.waiting.push(asked.id);
                    let generation = job.generation;
                    self.asks.push((
                        asked.id,
                        Ask::Part {
                            key: *key,
                            generation,
                        },
                    ));
                }
            }
        }
        for owner in std::mem::take(&mut self.ended) {
            self.writes.release(owner);
        }
        self.resumed = None;
        self.reads.needs(&needs_of(host.core()), from, self.event);
        self.reads.asked(&reads);
        let retries = self.reads.check(host);
        let wake_at = retries.into_iter().chain(self.timer).min();
        assert_eq!(host.wake_at(), wake_at, "the wake-up");
        self.writes.after(host);
        self.check_tasks(host);
        self.check_surfaces(host);
    }

    fn check_tasks(&self, host: &TestHost<Toy>) {
        let core = host.core();
        assert_eq!(core.seen.len(), self.seen, "archive tasks resumed");
        assert_eq!(core.notes, self.notes, "test tasks finished");
        assert_eq!(core.searched.len(), self.searched, "timers fired");
        let waiting =
            self.archives.len() + self.jobs.iter().map(|j| j.waiting.len()).sum::<usize>();
        let reads = self
            .reads
            .needed()
            .filter(|q| host.data().read(q).is_some_and(|r| r.asking))
            .count();
        assert_eq!(
            host.runtime().awaiting(),
            (reads, waiting, self.archives.len() + self.jobs.len()),
            "requests and tasks the runtime awaits"
        );
    }

    /// A surface is announced exactly when its snapshot changed.
    fn check_surfaces(&mut self, host: &TestHost<Toy>) {
        let output = host.last();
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
