//! How a [`FakeProvider`] answers a change it does not make: not now, never, or not at all.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use engine_core::ids::ProviderKey;
use engine_provider::{MailEdit, ProviderError, ProviderResult};

use super::FakeProvider;

/// How the server answers the change to one message, where it does not simply make it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditAnswer {
    /// It refuses for good.
    Refused,
    /// It may have made the change, and its answer is lost.
    Lost,
}

/// The answers a test set, by message.
pub(super) type Answers = HashMap<ProviderKey, EditAnswer>;

impl FakeProvider {
    /// The messages whose changes are answered otherwise than the rest, for a test to add to: one
    /// batch can then hold a refusal and a lost answer.
    pub(crate) fn answers_to(&self) -> Arc<Mutex<Answers>> {
        Arc::clone(&self.answers)
    }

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

    /// How the server answers `edit` for what it does or the message it names.
    pub(super) fn answers_edit(&self, edit: &MailEdit) -> ProviderResult<()> {
        match self.answers.lock().unwrap().get(edit.target()) {
            Some(EditAnswer::Refused) => return Err(ProviderError::permanent("change refused")),
            Some(EditAnswer::Lost) => {
                return Err(ProviderError::needs_confirmation("no answer to the change"));
            }
            None => {}
        }
        if self.cannot_purge && matches!(edit, MailEdit::Delete { .. }) {
            return Err(ProviderError::invalid_state("no UID EXPUNGE"));
        }
        Ok(())
    }
}
