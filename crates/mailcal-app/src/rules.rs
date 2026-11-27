//! Settings → Rules (`docs/mail-rules.md`): each account's mail rules as its server answered
//! them, kept here so the page is drawn from memory on every signal and read again when it
//! opens; the editor while one is open; and the writes, one at a time, off the caller's thread.
//!
//! **Privacy.** Rule names, values, addresses and folders are mail content. Nothing here logs
//! them, nor an account's id, which holds its address (`docs/logging.md`).

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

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
mod refind;
mod view;
mod work;
mod write;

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
    /// The account has not been dialled yet.
    NotKnownYet,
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
    /// Asks one account again, after it connected or what it is used for changed, and reads its
    /// rules when it is the one shown.
    Recheck(AccountId),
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
    /// The listing the editor works on: the one it opened on, or the one it last found its rule
    /// in. Kept while a later read fails, so the editor keeps its kinds and folders.
    base: Box<Listed>,
    /// The rule's position in `base`; `None` for a new rule.
    editing: Option<usize>,
    /// The rule as `base` holds it, which finds it again in a later listing.
    original: Option<MailRule>,
    draft: draft::Draft,
    outcome: Option<RulesOutcome>,
    /// Cancel was pressed while its save ran: it closes when the save ends.
    closing: bool,
}

/// What starts [`App::run_rules`] off the caller's thread, for work the core queues itself.
#[derive(Clone)]
struct Runner(Arc<dyn Fn() + Send + Sync>);

impl core::fmt::Debug for Runner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Runner")
    }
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
    /// Whether the page has opened, so an account that connects later is asked too.
    opened: bool,
    runner: Option<Runner>,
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

    fn work(&self) -> impl Iterator<Item = &Job> {
        self.running.iter().chain(&self.jobs)
    }

    /// Whether a change is being written or waits to be: the editor's fields are held.
    fn writing(&self) -> bool {
        self.work().any(|job| matches!(job, Job::Write { .. }))
    }

    /// Whether the rows, New and Refresh are held: any work runs or waits, or the editor is
    /// open. What the page draws as held and what the core refuses are this one answer.
    fn held(&self) -> bool {
        self.running.is_some() || !self.jobs.is_empty() || self.editor.is_some()
    }

    /// Whether the account picker is held: a change is written or waits, or the editor is open.
    fn picker_held(&self) -> bool {
        self.writing() || self.editor.is_some()
    }

    /// `account`'s rules, where they are listed.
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

    /// Records what a change came to, in one place only, so no client says it twice: a save's
    /// on its editor while the editor stays open, everything else on the page. An editor whose
    /// Cancel was pressed while its save ran closes now, and the page carries the outcome.
    fn record(&mut self, change: RulesChangeKind, result: RulesResult) {
        self.outcome_serial += 1;
        let outcome = RulesOutcome {
            serial: self.outcome_serial,
            change,
            result,
        };
        if change == RulesChangeKind::Save {
            match self.editor.as_mut() {
                Some(editor) if !editor.closing => {
                    editor.outcome = Some(outcome);
                    self.outcome = None;
                    return;
                }
                Some(_) => self.editor = None,
                None => {}
            }
        }
        self.outcome = Some(outcome);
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

    /// Gives the core what starts [`App::run_rules`] off the caller's thread, for the work it
    /// queues itself: asking an account that connected while the page is open.
    pub fn set_rules_runner(&self, runner: impl Fn() + Send + Sync + 'static) {
        self.rules_state().runner = Some(Runner(Arc::new(runner)));
    }

    /// `account` connected, or what it is used for changed: once the page has opened, it is
    /// asked again whether it offers rules, and read again when it is the one shown.
    pub(crate) fn rules_account_changed(&self, account: &AccountId) {
        let (start, runner) = {
            let mut state = self.rules_state();
            if !state.opened {
                return;
            }
            let start = state.queue(Job::Recheck(account.clone()));
            if start && state.runner.is_none() {
                // Nothing would run it: it waits for the next intent's run.
                state.draining = false;
            }
            (start, state.runner.clone())
        };
        self.observer.surface_changed(Surface::Rules);
        if start && let Some(Runner(run)) = runner {
            run();
        }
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
