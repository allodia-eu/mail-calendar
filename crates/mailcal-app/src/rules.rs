//! Settings → Rules (`docs/mail-rules.md`): each account's mail rules as its server answered
//! them, kept here so the page is drawn from memory on every signal and read again when it
//! opens; the editor while one is open; and the writes, one at a time, off the caller's thread.
//!
//! **Privacy.** Rule names, values, addresses and folders are mail content. Nothing here logs
//! them, nor an account's id, which holds its address (`docs/logging.md`).

use std::collections::{HashMap, VecDeque};

use engine_api::{AccountId, Provider};
use engine_core::{
    mail::Mailbox,
    rules::{MailRule, RuleSet, RuleVocabulary},
};
use mailcal_viewmodel::rules::{
    RulesChangeKind, RulesFailure, RulesOffer, RulesOutcome, RulesResult,
};

mod apply;
mod draft;
mod folders;
mod intent;
mod model;
mod offer;
mod view;
mod work;

pub use intent::{RuleConditionList, RuleEditorChange, RulesIntent};

use crate::{App, Surface};

/// Names one rule of one listing: what a row's id says, so an id from a listing read since names
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RuleRowId {
    listing: u64,
    index: usize,
}

impl RuleRowId {
    fn parse(id: &str) -> Option<Self> {
        let (listing, index) = id.split_once('.')?;
        Some(Self {
            listing: listing.parse().ok()?,
            index: index.parse().ok()?,
        })
    }
}

impl core::fmt::Display for RuleRowId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}.{}", self.listing, self.index)
    }
}

/// An account's rules as the server answered them.
#[derive(Debug, Clone)]
struct Listed {
    /// Which listing this is; grows with every read of any account.
    serial: u64,
    set: RuleSet,
    vocabulary: RuleVocabulary,
    /// The account's folders, as the store holds them.
    folders: Vec<Mailbox>,
    offers: offer::Offers,
}

/// What reading an account's rules came to.
#[derive(Debug, Clone)]
enum Listing {
    NotConnected,
    NotOffered,
    Failed(RulesFailure),
    Listed(Box<Listed>),
}

/// A change to the rules, by position in the listing it was asked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Toggle(usize),
    Move { from: usize, to: usize },
    Delete(usize),
    Save,
}

/// A piece of work, run one at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Job {
    /// Asks every account whether it offers rules, then reads the selected account's.
    Survey,
    Read(AccountId),
    Write {
        account: AccountId,
        /// The listing the change was asked on.
        listing: u64,
        change: Change,
    },
}

/// The editor while it is open.
#[derive(Debug, Clone)]
struct Editor {
    account: AccountId,
    /// The listing it was opened on, or last found its rule in.
    listing: u64,
    /// The rule's position in that listing; `None` for a new rule.
    editing: Option<usize>,
    /// The rule as read, which finds it again in a later listing.
    original: Option<MailRule>,
    draft: draft::Draft,
    outcome: Option<RulesOutcome>,
}

/// Settings → Rules, as the app holds it.
#[derive(Debug, Default)]
pub(crate) struct RulesState {
    selected: Option<AccountId>,
    offers: HashMap<AccountId, RulesOffer>,
    lists: HashMap<AccountId, Listing>,
    serial: u64,
    editor: Option<Editor>,
    jobs: VecDeque<Job>,
    running: Option<Job>,
    /// Whether a run is draining the jobs; a job queued meanwhile is run by it.
    draining: bool,
    outcome: Option<RulesOutcome>,
    outcome_serial: u64,
}

impl RulesState {
    /// Queues `job` unless it is queued or running already; `true` when nothing drains the jobs,
    /// so the caller must start [`App::run_rules`].
    fn queue(&mut self, job: Job) -> bool {
        if self.running.as_ref() != Some(&job) && !self.jobs.contains(&job) {
            self.jobs.push_back(job);
        }
        !std::mem::replace(&mut self.draining, true)
    }

    /// Whether a change is being written or waits to be.
    fn writing(&self) -> bool {
        self.running
            .iter()
            .chain(&self.jobs)
            .any(|job| matches!(job, Job::Write { .. }))
    }

    /// The selected account's rules, where they are listed.
    fn listed(&self, account: &AccountId) -> Option<&Listed> {
        match self.lists.get(account)? {
            Listing::Listed(listed) => Some(listed),
            _ => None,
        }
    }

    /// The rule `id` names in the selected account's current listing.
    fn row(&self, id: &str) -> Option<(AccountId, &Listed, usize)> {
        let id = RuleRowId::parse(id)?;
        let account = self.selected.clone()?;
        let listed = self.listed(&account)?;
        (listed.serial == id.listing && id.index < listed.set.rules.len())
            .then_some((account, listed, id.index))
    }

    fn record(&mut self, change: RulesChangeKind, result: RulesResult) -> RulesOutcome {
        self.outcome_serial += 1;
        let outcome = RulesOutcome {
            serial: self.outcome_serial,
            change,
            result,
        };
        self.outcome = Some(outcome.clone());
        outcome
    }
}

impl<P: Provider> App<P> {
    fn rules_state(&self) -> std::sync::MutexGuard<'_, RulesState> {
        self.rules.lock().expect("rules mutex poisoned")
    }

    /// Applies `intent`, and signals [`Surface::Rules`]. Returns at once: what reaches the
    /// network is queued, and `true` says nothing runs the queue, so the caller starts
    /// [`App::run_rules`] off its own thread.
    pub fn rules_intent(&self, intent: RulesIntent) -> bool {
        let start = self.apply_rules_intent(intent);
        self.observer.surface_changed(Surface::Rules);
        start
    }

    /// Forgets what was read for `account`, which is gone.
    pub(crate) fn forget_rules_account(&self, account: &AccountId) {
        let mut state = self.rules_state();
        state.offers.remove(account);
        state.lists.remove(account);
        if state.selected.as_ref() == Some(account) {
            state.selected = None;
        }
        if state
            .editor
            .as_ref()
            .is_some_and(|editor| editor.account == *account)
        {
            state.editor = None;
        }
    }
}

#[cfg(test)]
mod tests;
