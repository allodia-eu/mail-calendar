//! Generated sequences of intents, answers in any order, refusals, failures, aborts, change
//! notices, reconnects and time, checked against the model after every event.

use std::time::Duration;

use proptest::prelude::*;

use super::{
    model::Model,
    toy::{Change, Folder, Intent, Key, Toy},
};
use crate::testing::TestHost;

#[derive(Clone, Debug)]
enum Op {
    Select(u8),
    Leave,
    Move(u32),
    Archive(u32),
    Abort(u32),
    /// Replies to the open question at this index, in a way chosen by the kind.
    Reply {
        pick: usize,
        kind: u8,
    },
    /// Replies again to a question already answered.
    Stray(usize),
    Changed(Option<u8>),
    Reconnected,
    Advance(u16),
    Type,
    Dismiss,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (0..3u8).prop_map(Op::Select),
        1 => Just(Op::Leave),
        2 => (1..5u32).prop_map(Op::Move),
        2 => (1..3u32).prop_map(Op::Archive),
        1 => (1..3u32).prop_map(Op::Abort),
        8 => (any::<usize>(), any::<u8>()).prop_map(|(pick, kind)| Op::Reply { pick, kind }),
        1 => any::<usize>().prop_map(Op::Stray),
        2 => proptest::option::of(0..3u8).prop_map(Op::Changed),
        1 => Just(Op::Reconnected),
        2 => (0..5_000u16).prop_map(Op::Advance),
        1 => Just(Op::Type),
        1 => Just(Op::Dismiss),
    ]
}

/// Runs `ops`, checking the model after each, and returns every output for comparison.
fn run(ops: &[Op]) -> Vec<String> {
    let mut host = TestHost::new(Toy::with_folder_pane());
    let mut model = Model::new(&host);
    let mut answered = Vec::new();
    let mut outputs = Vec::new();
    for op in ops {
        let mut replied = None;
        match op {
            Op::Select(folder) => {
                host.intent(Intent::Select(Folder(*folder)));
            }
            Op::Leave => {
                host.intent(Intent::Leave);
            }
            Op::Move(item) => {
                host.intent(Intent::Move(*item));
            }
            Op::Archive(item) => {
                model.archive(*item);
                host.intent(Intent::Archive(*item));
            }
            Op::Abort(item) => {
                model.abort(*item);
                host.intent(Intent::Abort(Key::Archive(*item)));
            }
            Op::Reply { pick, kind } => {
                if host.open().is_empty() {
                    continue;
                }
                let id = host.open()[pick % host.open().len()].id;
                let reply = model.reply(id, *kind);
                host.reply(id, reply);
                answered.push(id);
                replied = Some(id);
            }
            Op::Stray(pick) => {
                if answered.is_empty() {
                    continue;
                }
                let id = answered[pick % answered.len()];
                let reply = model.reply(id, 0);
                let output = host.reply(id, reply);
                assert!(output.asked.is_empty(), "a stray answer asks nothing");
                assert!(output.changed.is_empty(), "a stray answer changes nothing");
                replied = Some(id);
            }
            Op::Changed(folder) => {
                let change = folder.map_or(Change::Folders, |f| Change::Folder(Folder(f)));
                model.changed(Some(change));
                host.changed(change);
            }
            Op::Reconnected => {
                model.changed(None);
                host.reconnected();
            }
            Op::Advance(millis) => {
                host.advance(Duration::from_millis(u64::from(*millis)));
            }
            Op::Type => {
                host.intent(Intent::Type("text"));
            }
            Op::Dismiss => {
                let Some((id, _)) = host.data().notices().next() else {
                    continue;
                };
                model.dismissed();
                host.intent(Intent::Dismiss(id));
            }
        }
        model.after(&host, replied);
        outputs.push(format!("{:?}", host.last()));
    }
    outputs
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
