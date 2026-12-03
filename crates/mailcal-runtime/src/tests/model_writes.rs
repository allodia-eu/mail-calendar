//! What the guarantees say about writes and overlays, from what the person sees: a pending
//! write's item stays hidden, a settled one's shows again, an accepted one's item is never shown
//! from data asked before the acceptance, and the overlays come in the order they were declared.

use super::{
    model_reads::{Reads, asked_by},
    toy::{Answer, Folder, Query, Snapshot, Surface, Toy},
};
use crate::{Id, testing::TestHost};

/// Who holds a task's overlay: an archive task by its item, a test's task by its key; with the
/// generation that started it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Owner {
    Archive(u32, u32),
    Job(u8, u32),
}

#[derive(Debug, PartialEq, Eq)]
enum State {
    Pending,
    /// Accepted; `shown` until the person's view shows data asked at or after `since`, or its
    /// folder is not on screen.
    Accepted {
        since: Id,
        shown: bool,
    },
    Settled,
}

struct Write {
    ask: Id,
    item: u32,
    folder: Folder,
    seq: u64,
    state: State,
}

#[derive(Default)]
pub(crate) struct Writes {
    all: Vec<Write>,
    held: Vec<(Owner, u32, u64)>,
    seq: u64,
    pub(crate) notices: usize,
}

/// How a test's reply settles a write.
pub(crate) enum Settles {
    Accepted,
    Refused,
    Failed,
}

impl Writes {
    fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    /// A task starts with an overlay hiding `item`.
    pub(crate) fn hold(&mut self, owner: Owner, item: u32) {
        let seq = self.next_seq();
        self.held.push((owner, item, seq));
    }

    /// A task ended, was aborted or replaced: what it still holds goes.
    pub(crate) fn release(&mut self, owner: Owner) {
        self.held.retain(|(o, ..)| *o != owner);
    }

    pub(crate) fn owns(&self, id: Id) -> bool {
        self.all.iter().any(|w| w.ask == id)
    }

    /// A write asked `id`, declared by `by` if a task declared it.
    pub(crate) fn write(&mut self, ask: Id, item: u32, folder: Folder, by: Option<Owner>) {
        let held = by.and_then(|owner| {
            self.held
                .iter()
                .position(|(o, i, _)| *o == owner && *i == item)
        });
        let seq = match held {
            Some(at) => self.held.remove(at).2,
            None => self.next_seq(),
        };
        self.all.push(Write {
            ask,
            item,
            folder,
            seq,
            state: State::Pending,
        });
    }

    /// The folder a reply to `ask` changes, if it settles a pending write that way.
    pub(crate) fn reply(&mut self, ask: Id, settles: &Settles, next: Id) -> Option<Folder> {
        let write = self
            .all
            .iter_mut()
            .find(|w| w.ask == ask && w.state == State::Pending)?;
        match settles {
            Settles::Accepted => {
                write.state = State::Accepted {
                    since: next,
                    shown: true,
                };
                Some(write.folder)
            }
            Settles::Refused => {
                write.state = State::Settled;
                self.notices += 1; // every write of the toy says a refusal
                None
            }
            Settles::Failed => {
                write.state = State::Settled;
                self.notices += 1; // and a failure
                Some(write.folder)
            }
        }
    }

    /// After an event: an accepted write stops showing once its folder is off screen or shows
    /// data asked after the acceptance. Then every guarantee is checked.
    pub(crate) fn after(&mut self, host: &TestHost<Toy>) {
        let selected = host.core().selected;
        for write in &mut self.all {
            if let State::Accepted { since, shown } = &mut write.state {
                let page = Reads::shown(host, &Query::Page(write.folder));
                if selected != Some(write.folder) || page.is_some_and(|id| id >= *since) {
                    *shown = false;
                }
            }
        }
        let mut expected: Vec<(u64, u32)> = self
            .all
            .iter()
            .filter(|w| {
                matches!(
                    w.state,
                    State::Pending | State::Accepted { shown: true, .. }
                )
            })
            .map(|w| (w.seq, w.item))
            .collect();
        expected.extend(self.held.iter().map(|(_, item, seq)| (*seq, *item)));
        expected.sort_unstable();
        let expected: Vec<u32> = expected.into_iter().map(|(_, item)| item).collect();
        let data = host.data();
        let overlays: Vec<u32> = data.overlays().map(|h| h.0).collect();
        assert_eq!(
            overlays, expected,
            "the overlays, in the order they were declared"
        );
        assert_eq!(data.notices().count(), self.notices, "notices");

        // Whatever its state: an item a write moved is never shown from a page asked before the
        // server accepted the move.
        if let Snapshot::List(Some(list)) = host.snapshot(Surface::List)
            && let Some(Answer::Rows(rows)) =
                data.read(&Query::Page(list.folder)).and_then(|r| r.value)
        {
            let page = asked_by(&Answer::Rows(rows.clone())).unwrap();
            for write in &self.all {
                if let State::Accepted { since, .. } = write.state
                    && write.folder == list.folder
                    && page < since
                {
                    assert!(
                        !list.rows.contains(&write.item),
                        "{} was moved, and page {page} predates the acceptance",
                        write.item
                    );
                }
            }
            let visible: Vec<u32> = rows
                .iter()
                .copied()
                .filter(|r| !expected.contains(r))
                .collect();
            assert_eq!(list.rows, visible, "the list hides exactly the overlays");
        }
    }
}
