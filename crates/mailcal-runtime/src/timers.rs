//! Keyed timers on the host's time.

use crate::{Core, Cx, wire::Time};

pub(crate) type Fire<C> = Box<dyn for<'a> FnOnce(&mut C, &mut Cx<'a, C>)>;

struct Timer<C: Core> {
    key: C::Key,
    at: Time,
    /// The order it was set in.
    seq: u64,
    fire: Fire<C>,
}

/// The timers set and not yet fired.
pub(crate) struct Timers<C: Core> {
    next_seq: u64,
    set: Vec<Timer<C>>,
}

impl<C: Core> Timers<C> {
    pub(crate) fn new() -> Self {
        Self {
            next_seq: 0,
            set: Vec::new(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.set.len()
    }

    /// Sets a timer under `key`, replacing the one there was.
    pub(crate) fn set(&mut self, key: C::Key, at: Time, fire: Fire<C>) {
        self.cancel(&key);
        self.next_seq += 1;
        let seq = self.next_seq;
        self.set.push(Timer { key, at, seq, fire });
    }

    pub(crate) fn cancel(&mut self, key: &C::Key) {
        self.set.retain(|t| t.key != *key);
    }

    /// A mark: timers set after it are not due in the round that took it, so a timer that sets
    /// itself again waits for the next event.
    pub(crate) fn mark(&self) -> u64 {
        self.next_seq
    }

    /// Takes the earliest timer due at `now` and set at or before `mark`; of two due at once, the
    /// one set first.
    pub(crate) fn pop_due(&mut self, now: Time, mark: u64) -> Option<Fire<C>> {
        let at = self
            .set
            .iter()
            .enumerate()
            .filter(|(_, t)| t.at <= now && t.seq <= mark)
            .min_by_key(|(_, t)| (t.at, t.seq))
            .map(|(at, _)| at)?;
        Some(self.set.remove(at).fire)
    }

    pub(crate) fn next(&self) -> Option<Time> {
        self.set.iter().map(|t| t.at).min()
    }
}
