//! How a [`FakeProvider`] answers a change it does not make: not now, never, or not at all.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use engine_core::ids::ProviderKey;
use engine_provider::{MailEdit, ProviderError, ProviderResult};

use super::FakeProvider;

impl FakeProvider {
    /// A shared handle to this provider's failure switch, so a test can knock it offline (and
    /// back) between refreshes to exercise unreachable → recovered. A change then fails for now,
    /// which an outbox keeps and tries again.
    pub(crate) fn failure_switch(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.fail)
    }

    /// A shared handle that, when on, makes the server refuse every change **for good**: the
    /// outcome an outbox does not retry, as opposed to [`failure_switch`](Self::failure_switch)'s
    /// "not now".
    pub(crate) fn refusal_switch(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.refuse_edits)
    }

    /// A shared handle that, when on, loses the answer to every change: the server may have made
    /// it, and nobody knows. On beside [`failure_switch`](Self::failure_switch), the change
    /// leaves before the server goes away.
    pub(crate) fn unanswered_switch(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.unanswered)
    }

    /// The messages every later sync reports as gone from the server, for a test to add to.
    pub(crate) fn late_deletions(&self) -> Arc<Mutex<Vec<ProviderKey>>> {
        Arc::clone(&self.deleted)
    }

    /// The answer to a change, as the switches have it.
    pub(super) fn answers_change(&self) -> ProviderResult<()> {
        if self.unanswered.load(Ordering::SeqCst) {
            return Err(ProviderError::needs_confirmation("no answer to the change"));
        }
        if self.fail.load(Ordering::SeqCst) {
            return Err(ProviderError::retryable("account unreachable"));
        }
        if self.refuse_edits.load(Ordering::SeqCst) {
            return Err(ProviderError::permanent("change refused"));
        }
        Ok(())
    }

    /// A server that cannot delete one message for good, as an IMAP server without `UID EXPUNGE`
    /// cannot: the delete is refused before anything is sent, and every other change is made.
    pub(crate) fn that_cannot_purge(mut self) -> Self {
        self.cannot_purge = true;
        self
    }

    /// How the server answers `edit` when it is a delete for good.
    pub(super) fn answers_purge(&self, edit: &MailEdit) -> ProviderResult<()> {
        if self.cannot_purge && matches!(edit, MailEdit::Delete { .. }) {
            return Err(ProviderError::invalid_state("no UID EXPUNGE"));
        }
        Ok(())
    }
}
