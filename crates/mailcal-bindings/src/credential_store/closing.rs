//! The last attempt to store what the host's store refused or has not answered yet: as the app
//! closes or leaves the screen, and where a core or a background pass ends.
//!
//! What follows may be the process ending, so somebody waits for it, and a store that does not
//! answer may not hold them up. A call of the host cannot be broken off either. So the attempt runs
//! on a thread of its own, which nobody waits for longer than [`LONGEST_WAIT`].

use std::{
    sync::{Arc, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};

use super::CredentialWrites;
use crate::{MailcalApp, account_registry::Offer};

/// How long anybody waits for the attempt.
pub(crate) const LONGEST_WAIT: Duration = Duration::from_secs(2);

#[uniffi::export]
impl MailcalApp {
    /// Waits for each sign-in that is being stored, and offers the host's store once more each one
    /// it refused earlier, for two seconds at most. Answers whether every sign-in is stored now,
    /// and every removed one erased, for the host's log; what is not goes with the process, and its
    /// account asks to be signed in again at the next launch.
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
    /// ([`CredentialStoreError::Declined`](crate::CredentialStoreError::Declined)) is asked once
    /// more by each call. Once they decline one, no other that was declined is offered in that
    /// call.
    ///
    /// Safe to call twice, also at the same time. After it returns the core may be dropped or go on
    /// being used, whatever it answered: a store that had not answered yet is waited for by nobody.
    pub fn store_unsaved_sign_ins(&self) -> bool {
        self.credential_store
            .store_refused_within(Offer::Everything, LONGEST_WAIT)
    }
}

impl CredentialWrites {
    /// Waits for what is being stored, offers the store each refused document and erase of `offer`
    /// once, and waits for that, all for no longer than `limit`. One such attempt runs at a time; a
    /// second call waits for it and makes its own of what is left. Answers whether nothing is left.
    pub(crate) fn store_refused_within(self: &Arc<Self>, offer: Offer, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        let changes = self.documents().changes();
        if changes.none_by(until)
            && let Some(attempt) = self.attempt.begin_alone_by(until)
            && !self.documents().every_refused(offer).is_empty()
        {
            self.store_refused_apart(offer, attempt);
            self.attempt.none_by(until);
        }
        // In this order: what is refused is noted before it stops being under way.
        let answered = changes.none_by(until);
        self.given_up.store(!answered, Ordering::Relaxed);
        answered && self.documents().every_refused(Offer::Everything).is_empty()
    }

    /// [`Self::store_refused_within`] as a core ends, by the time this answers. Asks nobody again
    /// what they declined, and waits no more for a store that has not answered since somebody last
    /// stopped waiting for it.
    pub(crate) fn store_refused_at_the_end(self: &Arc<Self>) -> Instant {
        let now = Instant::now();
        let given_up =
            self.given_up.load(Ordering::Relaxed) && !self.documents().changes().none_by(now);
        let limit = if given_up {
            Duration::ZERO
        } else {
            LONGEST_WAIT
        };
        self.store_refused_within(Offer::NotDeclined, limit);
        now + limit
    }

    /// Offers the store what it refused, once, on a thread of its own, which drops `until_ended`
    /// when it is done. That is at once when the system starts no thread: it stays refused.
    pub(super) fn store_refused_apart(
        self: &Arc<Self>,
        offer: Offer,
        until_ended: impl Send + 'static,
    ) {
        let writes = Arc::clone(self);
        let started = thread::Builder::new()
            .name("mailcal-store-refused".to_owned())
            .spawn(move || {
                let _until_ended = until_ended;
                writes.store_refused(offer);
            });
        if let Err(err) = started {
            log::warn!(
                "credentials: a sign-in the secure store had refused could not be offered to it \
                 again ({err})"
            );
        }
    }
}
