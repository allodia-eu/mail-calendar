//! The meetings asked of a service through an account that answered with a failure, and the key
//! each was asked under (`docs/conferencing.md`, rule 15).
//!
//! Saving the same event again asks under the same key. A service that keeps it answers with the
//! meeting the first request made, where the answer to that one was lost, instead of making a
//! second. Session state: a repeat after a restart is a new request.

use std::sync::Mutex;

use engine_api::{AccountId, MeetingKey, MeetingRequest, UtcDateTime};

/// See the module docs.
#[derive(Default)]
pub(crate) struct UnansweredMeetings(Mutex<Vec<(AccountId, MeetingRequest)>>);

impl UnansweredMeetings {
    /// The key the meeting `title` from `start` to `end` was last asked of `account` under, while
    /// that request has no meeting to show for it.
    pub(crate) fn key(
        &self,
        account: &AccountId,
        title: &str,
        start: UtcDateTime,
        end: UtcDateTime,
    ) -> Option<MeetingKey> {
        self.held()
            .iter()
            .find(|(asked, request)| {
                asked == account
                    && request.title == title
                    && request.start == start
                    && request.end == end
            })
            .map(|(_, request)| request.key.clone())
    }

    /// Records whether `account` made the meeting `request` asked for.
    pub(crate) fn settle(&self, account: &AccountId, request: &MeetingRequest, made: bool) {
        let mut held = self.held();
        held.retain(|(_, asked)| asked.key != request.key);
        if !made {
            held.push((account.clone(), request.clone()));
        }
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Vec<(AccountId, MeetingRequest)>> {
        self.0.lock().expect("unanswered meetings poisoned")
    }
}
