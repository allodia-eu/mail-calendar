//! What the message's editor keeps to send what was written in order (`super::message`).
//!
//! Reading the editor is two round trips: its change count, then, where that moved, its HTML. A
//! read started while another is between its trips must not let what waits on it (Save, Discard,
//! another account) go before the other's `SetMessage`, so every read is counted until it ends and
//! what waits runs only once none is left. A load starts a new generation: an answer to a read
//! begun before it is dropped, and nothing counts as an edit until the load's own count is in.

use crate::ui::composer_revision::EditorRevision;

/// The bookkeeping, over what waits on a read (`T`).
pub(super) struct Sync<T> {
    /// Moves with each load.
    generation: u64,
    /// The seed last loaded.
    loaded: Option<u64>,
    revision: EditorRevision,
    /// Reads started and not ended.
    reading: u32,
    /// What runs once no read is left, in the order it was asked.
    waiting: Vec<T>,
}

impl<T> Default for Sync<T> {
    fn default() -> Self {
        Self {
            generation: 0,
            loaded: None,
            revision: EditorRevision::default(),
            reading: 0,
            waiting: Vec::new(),
        }
    }
}

/// One read of the editor, from [`Sync::begin`] to [`Sync::end`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Read {
    generation: u64,
}

impl<T> Sync<T> {
    /// Whether the message with `seed` is to be loaded: one the editor has not loaded.
    pub(super) fn reloads(&self, seed: u64) -> bool {
        self.loaded != Some(seed)
    }

    /// The message with `seed` goes in: a new generation, in which nothing counts as an edit until
    /// [`Sync::seeded`] is told what the load left.
    pub(super) fn load(&mut self, seed: u64) -> Read {
        self.generation += 1;
        self.loaded = Some(seed);
        self.revision = EditorRevision::Seeding;
        Read {
            generation: self.generation,
        }
    }

    /// The change count `load` left: the baseline, where no other load came since.
    pub(super) fn seeded(&mut self, load: Read, count: Option<i32>) {
        if load.generation == self.generation {
            self.revision = EditorRevision::seeded(count);
        }
    }

    /// Starts a read, with `then` to run once it and every read before it have ended.
    pub(super) fn begin(&mut self, then: T) -> Read {
        self.reading += 1;
        self.waiting.push(then);
        Read {
            generation: self.generation,
        }
    }

    /// The change count `read` got: whether the editor's HTML is to be read and sent.
    pub(super) fn counted(&mut self, read: Read, count: Option<i32>) -> bool {
        match count {
            Some(now) if read.generation == self.generation => self.revision.changed(now),
            _ => false,
        }
    }

    /// The HTML `read` got is sent, with the seed it was written over; `None` where a load came
    /// since, and it is dropped.
    pub(super) fn written(&self, read: Read) -> Option<u64> {
        self.loaded.filter(|_| read.generation == self.generation)
    }

    /// Ends a read: what waits, once no read is left.
    pub(super) fn end(&mut self) -> Vec<T> {
        self.reading = self.reading.saturating_sub(1);
        if self.reading == 0 {
            std::mem::take(&mut self.waiting)
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Sync;

    /// A read that saw nothing new, started while another is between its trips, waits for it:
    /// Save never goes before the last keystrokes.
    #[test]
    fn what_waits_runs_after_every_read_before_it() {
        let mut sync = Sync::default();
        let load = sync.load(1);
        sync.seeded(load, Some(4));
        let first = sync.begin("sample");
        assert!(sync.counted(first, Some(6)), "typed: the HTML is read");
        let save = sync.begin("save");
        assert!(!sync.counted(save, Some(6)), "nothing new since");
        assert!(
            sync.end().is_empty(),
            "the sample's HTML is still on its way"
        );
        assert_eq!(
            sync.written(first),
            Some(1),
            "sent over the seed it was written on"
        );
        assert_eq!(sync.end(), ["sample", "save"], "then Save, in order");
    }

    #[test]
    fn a_read_begun_before_a_load_is_dropped() {
        let mut sync = Sync::default();
        let load = sync.load(1);
        sync.seeded(load, Some(4));
        let read = sync.begin(());
        assert!(sync.counted(read, Some(5)));
        sync.load(2);
        assert_eq!(
            sync.written(read),
            None,
            "the old words never reach the new message"
        );
        let late = sync.begin(());
        assert!(!sync.counted(read, Some(9)), "nor its count");
        assert!(
            !sync.counted(late, Some(9)),
            "nothing counts before the load's own count"
        );
    }

    #[test]
    fn the_load_left_is_the_baseline_not_an_edit() {
        let mut sync = Sync::default();
        assert!(sync.reloads(1));
        let load = sync.load(1);
        assert!(!sync.reloads(1), "typing moves no seed");
        assert!(sync.reloads(2));
        let stale = sync.load(2);
        let load_again = sync.load(3);
        sync.seeded(stale, Some(1));
        sync.seeded(load, Some(1));
        let read = sync.begin(());
        assert!(
            !sync.counted(read, Some(1)),
            "an older load's count sets nothing"
        );
        sync.seeded(load_again, Some(7));
        assert!(!sync.counted(read, Some(7)));
        assert!(sync.counted(read, Some(8)));
        assert_eq!(
            sync.written(read),
            Some(3),
            "sent over the seed loaded last"
        );
    }

    #[test]
    fn with_nothing_reading_what_waits_runs_at_once() {
        let mut sync = Sync::default();
        sync.begin("discard");
        assert_eq!(sync.end(), ["discard"]);
        assert!(sync.end().is_empty(), "an extra end runs nothing twice");
    }
}
