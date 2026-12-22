//! The gates with which a test holds a [`FakeProvider`](super::FakeProvider) call open.

use std::sync::Arc;

use tokio::sync::Notify;

/// Holds each `edit_mail` until a test releases it, announcing its arrival first.
pub(crate) struct EditGate {
    /// Signalled as each edit enters, so a test waits for the write to be genuinely in
    /// flight rather than sleeping and hoping.
    pub(super) entered: Arc<Notify>,
    /// Awaited by each edit; a test releases them by notifying.
    pub(super) release: Arc<Notify>,
}

impl EditGate {
    pub(crate) fn new() -> Self {
        Self {
            entered: Arc::new(Notify::new()),
            release: Arc::new(Notify::new()),
        }
    }

    /// Waits until an edit has entered the provider.
    pub(crate) async fn await_entry(&self) {
        self.entered.notified().await;
    }

    /// Lets one waiting edit through.
    pub(crate) fn release_one(&self) {
        self.release.notify_one();
    }

    pub(super) fn share(&self) -> Self {
        Self {
            entered: Arc::clone(&self.entered),
            release: Arc::clone(&self.release),
        }
    }
}

pub(super) struct StreamGate {
    pub(super) after_commit: Arc<Notify>,
    pub(super) finish: Arc<Notify>,
}
