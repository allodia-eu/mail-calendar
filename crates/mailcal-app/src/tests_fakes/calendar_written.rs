//! The events a [`CalendarFake`](super::calendar::CalendarFake) was asked to create, which its
//! next event deltas deliver the way a server hands a client what changed since its cursor.

use std::sync::Mutex;

use engine_core::{
    calendar::Event,
    ids::{EventId, Uid},
    membership::Memberships,
};
use engine_provider::EventDraft;

/// Every event created on the fake, in order. A delta read delivers the ones created since the
/// cursor it was given, as of the moment the read began.
#[derive(Default)]
pub(crate) struct WrittenEvents(Mutex<Vec<Event>>);

impl WrittenEvents {
    /// Records the event `draft` created under `id`.
    pub(super) fn record(&self, id: EventId, draft: &EventDraft) {
        let uid = Uid::new(draft.uid.as_str().to_owned()).unwrap();
        let memberships = Memberships::of_one(draft.calendar.clone());
        let event = Event::new(id, uid, memberships, draft.start.clone());
        self.0.lock().unwrap().push(event);
    }

    /// How many events have been created so far.
    pub(super) fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    /// The events a read that began when `seen` had been created delivers to a client whose
    /// cursor (`ev-<n>`) was issued after `n - 2` of them.
    pub(super) fn delivered(&self, cursor: &str, seen: usize) -> Vec<Event> {
        let issued = cursor
            .strip_prefix("ev-")
            .and_then(|n| n.parse::<usize>().ok())
            .map_or(0, |n| n.saturating_sub(2));
        self.0.lock().unwrap()[issued.min(seen)..seen].to_vec()
    }
}
