//! A fake account's automatic reply: one reply kept in memory under a version, written under the
//! engine's precondition as an adapter writes it, with failures a test scripts.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use engine_api::{
    AccountId, ProviderError, ProviderResult, RulesEffect, Vacation, VacationPrecondition,
    VacationReceipt, VacationResponse, VacationVersion, VacationVocabulary, WindowSupport,
    WriteGuard,
};

use super::FakeProvider;

/// JMAP's vocabulary: either end of a window, a subject, both bodies, everyone.
pub(crate) fn jmap_vacation() -> VacationVocabulary {
    VacationVocabulary::everyone()
        .with_window(WindowSupport::EitherEnd)
        .with_subject()
        .with_text_and_html()
}

/// What the fake server holds and what a test has scripted.
#[derive(Debug)]
pub(crate) struct HeldReply {
    pub(crate) reply: VacationResponse,
    pub(crate) version: u64,
    pub(crate) vocabulary: VacationVocabulary,
    /// Every reply written, in order.
    pub(crate) writes: Vec<VacationResponse>,
    /// How many times the reply was read.
    pub(crate) reads: usize,
    /// Failures the next reads answer, in order.
    pub(crate) read_failures: VecDeque<ProviderError>,
    /// Failures the next writes answer, in order, each before anything is stored, unless
    /// `stored_anyway`.
    pub(crate) write_failures: VecDeque<ProviderError>,
    /// Whether a scripted write failure stores the reply first: a write whose answer was lost.
    pub(crate) stored_anyway: bool,
    /// What the next write answers it did to the account's rules.
    pub(crate) rules: RulesEffect,
}

/// A fake account's automatic reply.
#[derive(Debug)]
pub(crate) struct FakeVacation {
    pub(crate) held: Mutex<HeldReply>,
}

impl FakeVacation {
    /// An account holding `reply`, in `vocabulary`.
    pub(crate) fn new(reply: VacationResponse, vocabulary: VacationVocabulary) -> Arc<Self> {
        Arc::new(Self {
            held: Mutex::new(HeldReply {
                reply,
                version: 1,
                vocabulary,
                writes: Vec::new(),
                reads: 0,
                read_failures: VecDeque::new(),
                write_failures: VecDeque::new(),
                stored_anyway: false,
                rules: RulesEffect::Untouched,
            }),
        })
    }

    pub(crate) fn held(&self) -> std::sync::MutexGuard<'_, HeldReply> {
        self.held.lock().unwrap()
    }

    /// Someone else changes the reply: the version moves.
    pub(crate) fn changed_elsewhere(&self, reply: VacationResponse) {
        let mut held = self.held();
        held.reply = reply;
        held.version += 1;
    }
}

impl FakeProvider {
    /// The account offers `reply`.
    pub(crate) fn with_vacation(mut self, reply: Arc<FakeVacation>) -> Self {
        self.vacation = Some(reply);
        self
    }
}

fn version(held: &HeldReply) -> VacationVersion {
    VacationVersion::new(held.version.to_string())
}

#[async_trait::async_trait]
impl Vacation for FakeVacation {
    async fn vocabulary(&self, _account: &AccountId) -> ProviderResult<VacationVocabulary> {
        Ok(self.held().vocabulary.clone())
    }

    fn vacation_write_guard(&self) -> WriteGuard {
        WriteGuard::Enforced
    }

    async fn read_vacation(&self, _account: &AccountId) -> ProviderResult<VacationResponse> {
        let mut held = self.held();
        held.reads += 1;
        if let Some(err) = held.read_failures.pop_front() {
            return Err(err);
        }
        let mut reply = held.reply.clone();
        reply.version = Some(version(&held));
        Ok(reply)
    }

    async fn set_vacation(
        &self,
        _account: &AccountId,
        precondition: VacationPrecondition<'_>,
        new: &VacationResponse,
    ) -> ProviderResult<VacationReceipt> {
        let mut held = self.held();
        if new.window.is_empty() || !held.vocabulary.lost_parts(new).is_empty() {
            return Err(ProviderError::item_unavailable("the reply cannot be held"));
        }
        if let Some(guard) = precondition.version(WriteGuard::Enforced)?
            && guard != &version(&held)
        {
            return Err(ProviderError::conflict("the reply moved"));
        }
        let failure = held.write_failures.pop_front();
        if let Some(err) = failure.as_ref().filter(|_| !held.stored_anyway) {
            return Err(err.reworded(err.detail()));
        }
        let mut stored = new.clone();
        stored.version = None;
        stored.raw = None;
        held.reply = stored;
        held.version += 1;
        held.writes.push(new.clone());
        if let Some(err) = failure {
            return Err(err);
        }
        Ok(VacationReceipt::new(Some(version(&held)), held.rules))
    }
}
