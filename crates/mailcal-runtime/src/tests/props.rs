//! Generated sequences of intents, replies of every kind in any order, aborts, tasks that join,
//! race and spawn, change notices, reconnects and wake-ups, checked against the model after every
//! event.

use std::{future::Future, pin::Pin};

use proptest::prelude::*;

use super::{
    combinators::{Race, Unordered, job},
    model::{ITEMS, JobKind, Model},
    toy::{Change, Folder, Intent, Job, Key, Question, Toy},
};
use crate::{Id, Io, Time, testing::TestHost};

#[derive(Clone, Copy, Debug)]
enum Op {
    Select(u8),
    Leave,
    Move(usize),
    Archive(u32),
    AbortArchive(u32),
    Job(u8, JobKind),
    AbortJob(u8),
    /// Replies to the open question at this index, in a way chosen by the kind.
    Reply {
        pick: usize,
        kind: u8,
    },
    /// Replies again to a question already answered, or to one never asked.
    Stray(usize),
    Changed(Option<u8>),
    Reconnected,
    /// Moves the clock to the wake-up the runtime asked for.
    Wake,
    Type,
    Dismiss,
}

fn op() -> impl Strategy<Value = Op> {
    let kind = prop_oneof![
        (1..5u8).prop_map(JobKind::Join),
        Just(JobKind::Race),
        Just(JobKind::Nested),
        (0..ITEMS.len()).prop_map(|i| JobKind::Hold(ITEMS[i])),
    ];
    prop_oneof![
        3 => (0..3u8).prop_map(Op::Select),
        1 => Just(Op::Leave),
        2 => (0..ITEMS.len()).prop_map(Op::Move),
        2 => (0..2usize).prop_map(|i| Op::Archive(ITEMS[i])),
        1 => (0..2usize).prop_map(|i| Op::AbortArchive(ITEMS[i])),
        2 => (0..3u8, kind).prop_map(|(key, kind)| Op::Job(key, kind)),
        1 => prop_oneof![0..3u8, 10..13u8].prop_map(Op::AbortJob),
        10 => (any::<usize>(), any::<u8>()).prop_map(|(pick, kind)| Op::Reply { pick, kind }),
        1 => any::<usize>().prop_map(Op::Stray),
        2 => proptest::option::of(0..3u8).prop_map(Op::Changed),
        1 => Just(Op::Reconnected),
        2 => Just(Op::Wake),
        1 => Just(Op::Type),
        1 => Just(Op::Dismiss),
    ]
}

fn note(io: &Io<Toy>, key: u8) -> impl Future<Output = ()> + use<> {
    io.update(move |core: &mut Toy, _| core.notes.push(u32::from(key)))
}

type Asking = Pin<Box<dyn Future<Output = crate::Reply<super::toy::Answer, super::toy::Reason>>>>;

fn join(key: u8, n: u8) -> Job {
    job(move |io| async move {
        let asks = (0..n)
            .map(|part| Box::pin(io.ask(Question::Part(key, part))) as Asking)
            .collect();
        Unordered::new(asks).await;
        note(&io, key).await;
    })
}

fn task(key: u8, kind: JobKind) -> Job {
    match kind {
        JobKind::Join(n) => join(key, n),
        JobKind::Race => job(move |io| async move {
            let first = io.ask(Question::Part(key, 0));
            let second = io.ask(Question::Part(key, 1));
            Race(Some(first), Some(second)).await;
            note(&io, key).await;
        }),
        JobKind::Nested => job(move |io| async move {
            io.ask(Question::Part(key, 0)).await;
            io.update(move |core: &mut Toy, cx| {
                core.notes.push(u32::from(key));
                cx.task(Key::Job(key + 10), join(key + 10, 2));
            })
            .await;
        }),
        JobKind::Hold(item) => job(move |io| async move {
            io.ask(Question::Part(key, 0)).await;
            io.update(move |core: &mut Toy, cx| {
                if let Some(from) = core.selected {
                    Toy::move_item(cx, item, from);
                }
            })
            .await;
            io.ask(Question::Part(key, 1)).await;
            note(&io, key).await;
        }),
    }
}

/// Runs `ops`, checking the model after each, and returns every output for comparison.
fn run(ops: &[Op]) -> Vec<String> {
    let mut host = TestHost::new(Toy::with_folder_pane());
    let mut model = Model::new(&host);
    let mut answered = Vec::new();
    let mut outputs = Vec::new();
    for op in ops {
        let now = host.now();
        match op {
            Op::Wake => {
                let Some(at) = host.wake_at() else {
                    continue;
                };
                model.before(at.max(now));
                host.wake();
            }
            Op::Reply { pick, kind } => {
                if host.open().is_empty() {
                    continue;
                }
                let id = host.open()[pick % host.open().len()].id;
                model.before(now);
                let reply = model.reply(id, *kind, now, host.core().selected);
                host.reply(id, reply);
                answered.push(id);
            }
            Op::Stray(pick) => {
                let id = match answered.len() {
                    0 => Id::from_raw(u64::MAX - 1),
                    n => answered[pick % n],
                };
                model.before(now);
                let reply = model.reply(id, 0, now, host.core().selected);
                let output = host.reply(id, reply);
                assert!(output.asked.is_empty(), "a stray reply asks nothing");
                assert!(output.changed.is_empty(), "a stray reply changes nothing");
            }
            Op::Dismiss => {
                let Some((id, _)) = host.data().notices().next() else {
                    continue;
                };
                model.before(now);
                model.dismissed();
                host.intent(Intent::Dismiss(id));
            }
            op => {
                model.before(now);
                send(&mut host, &mut model, *op, now);
            }
        }
        model.after(&host);
        outputs.push(format!("{:?}", host.last()));
    }
    outputs
}

fn send(host: &mut TestHost<Toy>, model: &mut Model, op: Op, now: Time) {
    match op {
        Op::Select(folder) => {
            host.intent(Intent::Select(Folder(folder)));
        }
        Op::Leave => {
            host.intent(Intent::Leave);
        }
        Op::Move(item) => {
            host.intent(Intent::Move(ITEMS[item]));
        }
        Op::Archive(item) => {
            model.archive(item);
            host.intent(Intent::Archive(item));
        }
        Op::AbortArchive(item) => {
            model.abort_archive(item);
            host.intent(Intent::Abort(Key::Archive(item)));
        }
        Op::Job(key, kind) => {
            model.job(key, kind);
            let job = task(key, kind);
            match kind {
                JobKind::Hold(item) => host.intent(Intent::Hold(Key::Job(key), job, item)),
                _ => host.intent(Intent::Run(Key::Job(key), job)),
            };
        }
        Op::AbortJob(key) => {
            model.abort_job(key);
            host.intent(Intent::Abort(Key::Job(key)));
        }
        Op::Changed(folder) => {
            let change = folder.map_or(Change::Folders, |f| Change::Folder(Folder(f)));
            model.changed(Some(&change));
            host.changed(change);
        }
        Op::Reconnected => {
            model.changed(None);
            host.reconnected();
        }
        Op::Type => {
            model.typed(now);
            host.intent(Intent::Type("text"));
        }
        Op::Wake | Op::Reply { .. } | Op::Stray(_) | Op::Dismiss => unreachable!(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn every_guarantee_holds_whatever_the_order(ops in proptest::collection::vec(op(), 1..80)) {
        run(&ops);
    }

    #[test]
    fn the_same_events_give_the_same_outputs(ops in proptest::collection::vec(op(), 1..40)) {
        prop_assert_eq!(run(&ops), run(&ops));
    }
}
