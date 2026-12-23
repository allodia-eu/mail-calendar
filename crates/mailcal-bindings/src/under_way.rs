//! How much of something is under way, for whoever waits for the end of it.

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

/// Counts what is under way.
#[derive(Clone, Default)]
pub(crate) struct Count(Arc<(Mutex<usize>, Condvar)>);

impl Count {
    /// Begins one, which ends when the answer is dropped.
    pub(crate) fn begin(&self) -> UnderWay {
        *self.count() += 1;
        UnderWay(self.clone())
    }

    /// Begins one as soon as none is under way; `None` when that is not so by `until`. Of two that
    /// wait, one begins and the other goes on waiting.
    pub(crate) fn begin_alone_by(&self, until: Instant) -> Option<UnderWay> {
        let mut count = self.count_by(until);
        if *count > 0 {
            return None;
        }
        *count += 1;
        drop(count);
        Some(UnderWay(self.clone()))
    }

    /// Whether none is under way, waiting for that until `until`.
    pub(crate) fn none_by(&self, until: Instant) -> bool {
        *self.count_by(until) == 0
    }

    fn count_by(&self, until: Instant) -> MutexGuard<'_, usize> {
        let left = until.saturating_duration_since(Instant::now());
        self.0
            .1
            .wait_timeout_while(self.count(), left, |count| *count > 0)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }

    fn count(&self) -> MutexGuard<'_, usize> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One that is under way, until it is dropped.
pub(crate) struct UnderWay(Count);

impl Drop for UnderWay {
    fn drop(&mut self) {
        *self.0.count() -= 1;
        self.0.0.1.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn one_begun_alone_has_nothing_beside_it_until_it_ends() {
        let count = Count::default();
        let first = count.begin_alone_by(Instant::now()).expect("none was");
        assert!(count.begin_alone_by(Instant::now()).is_none());
        assert!(!count.none_by(Instant::now()));

        let later = Instant::now() + Duration::from_secs(15);
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| count.begin_alone_by(later).is_some());
            drop(first);
            assert!(waiting.join().unwrap());
        });
        assert!(count.none_by(Instant::now()));
    }
}
