//! The last attempt to store what the host's store refused: as the app closes or leaves the screen,
//! and where a core or a background pass ends.
//!
//! What follows may be the process ending, so somebody waits for it, and a store that does not
//! answer may not hold them up. A call of the host cannot be broken off either. So the attempt runs
//! on a thread of its own, which nobody waits for longer than [`LONGEST_WAIT`].

use std::{
    sync::{Arc, Condvar, Mutex, PoisonError},
    time::{Duration, Instant},
};

use super::CredentialWrites;
use crate::MailcalApp;

/// How long anybody waits for the attempt.
pub(crate) const LONGEST_WAIT: Duration = Duration::from_secs(2);

#[uniffi::export]
impl MailcalApp {
    /// Offers the host's store once more each sign-in it refused earlier, and waits for that, for
    /// two seconds at most. Answers whether every sign-in is stored now, for the host's log; what
    /// is not goes with the process, and its account asks to be signed in again at the next launch.
    ///
    /// A host calls it where it calls [`Self::finish_saving_settings`], after that:
    ///
    /// - **macOS, Linux and Windows**: as the app quits, on the thread it quits on, since nothing
    ///   started there would run to its end.
    /// - **iOS and iPadOS**: as the app enters the background, off the main thread, inside a
    ///   background task that ends with the answer.
    /// - **Android**: in the activity's `onStop`, off the main thread. Nobody waits for it.
    ///
    /// Nearly always nothing is unsaved: then it returns at once, and the store is not asked. It
    /// asks no server. A person who declined to have a sign-in stored
    /// ([`CredentialStoreError::Declined`](crate::CredentialStoreError::Declined)) is not asked
    /// again.
    ///
    /// Safe to call twice, also at the same time. After it returns the core may be dropped or go on
    /// being used, whatever it answered: a store that had not answered yet is waited for by nobody.
    pub fn store_unsaved_sign_ins(&self) -> bool {
        self.credential_store.store_refused_within(LONGEST_WAIT)
    }
}

impl CredentialWrites {
    /// Offers the store each refused document once and waits for that for no longer than `limit`.
    /// One such attempt runs at a time; a second call waits for it and makes its own of what is
    /// left. Answers whether nothing is left to be stored.
    pub(crate) fn store_refused_within(self: &Arc<Self>, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        if self.attempt.has_ended_by(until) && !self.documents().every_to_offer().is_empty() {
            self.store_refused_apart(self.attempt.begin());
            self.attempt.has_ended_by(until);
        }
        self.documents().every_refused().is_empty()
    }

    /// Offers the store each refused document once, on a thread of its own, which drops
    /// `until_ended` when it is done.
    pub(super) fn store_refused_apart(self: &Arc<Self>, until_ended: impl Send + 'static) {
        let writes = Arc::clone(self);
        std::thread::spawn(move || {
            let _until_ended = until_ended;
            writes.store_refused();
        });
    }
}

/// Whether an attempt somebody waits for is under way.
#[derive(Clone, Default)]
pub(super) struct Attempt(Arc<(Mutex<bool>, Condvar)>);

impl Attempt {
    fn begin(&self) -> UnderWay {
        self.set(true);
        UnderWay(self.clone())
    }

    fn has_ended_by(&self, until: Instant) -> bool {
        let (under_way, ended) = &*self.0;
        let under_way = under_way.lock().unwrap_or_else(PoisonError::into_inner);
        let left = until.saturating_duration_since(Instant::now());
        let (under_way, _) = ended
            .wait_timeout_while(under_way, left, |under_way| *under_way)
            .unwrap_or_else(PoisonError::into_inner);
        !*under_way
    }

    fn set(&self, now: bool) {
        let (under_way, ended) = &*self.0;
        *under_way.lock().unwrap_or_else(PoisonError::into_inner) = now;
        ended.notify_all();
    }
}

/// An attempt under way, until it is dropped.
struct UnderWay(Attempt);

impl Drop for UnderWay {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
