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

use engine_api::{AccountId, MailRule, Mailbox, Provider, ProviderKey, RuleSet, RuleVocabulary};
use mailcal_rules::{
    labels::LabelLook,
    mail_rules::{RulesChangeKind, RulesFailure, RulesOffer, RulesOutcome, RulesResult},
};

mod apply;
mod asks;
mod draft;
mod folders;
mod from_message;
mod hooks;
mod intent;
mod keys;
mod labels;
mod model;
mod offer;
mod preview;
mod refind;
mod view;
mod work;
mod write;

pub use intent::{RuleConditionList, RuleEditorChange, RulesIntent};
pub(crate) use work::failure;

use crate::App;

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
    /// The account's labels, as the store holds them: how a rule's label is named and drawn.
    labels: Vec<LabelLook>,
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
    /// Opens the editor on a rule made from a message of `account`.
    FromMessage {
        account: AccountId,
        key: ProviderKey,
    },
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
    /// Save was pressed on a refused rule: every refusal shows, typed in or not.
    reveal: bool,
    /// The person confirmed a save that deletes mail for good; asked once per editor.
    deletes_confirmed: bool,
}

/// The rule focus goes back to once the editor closes: as it was read or written, and where.
#[derive(Debug, Clone)]
struct Focus {
    rule: MailRule,
    at: Option<usize>,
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
    /// Whether the person chose the account shown; until then rule 3 may move the selection.
    chosen: bool,
    runner: Option<Runner>,
    /// Starts [`App::run_offer_asks`], which the queue above never holds up (`asks.rs`).
    offer_runner: Option<Runner>,
    /// The accounts being asked whether they offer rules, each with the token of its ask: an ask
    /// whose token is gone (the account's uses changed, or it went) is dropped on arrival.
    asking: HashMap<AccountId, u64>,
    /// Asks queued and not started yet.
    to_ask: Vec<(AccountId, u64)>,
    ask_token: u64,
    /// When an ask last failed to reach each account, so a list redrawn on every sync does not
    /// dial it again at once (`asks.rs`).
    unreached: HashMap<AccountId, std::time::Instant>,
    /// How long an unreached account is left alone; `None` is [`asks::OFFER_BACKOFF`].
    offer_backoff: Option<std::time::Duration>,
    outcome: Option<RulesOutcome>,
    outcome_serial: u64,
    /// The rule the page gives focus back to once the editor closes; `None` gives it to New.
    focus: Option<Focus>,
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

    /// Whether the shown account's rules are being read, or wait to be: a read of them, the
    /// survey of every account that ends by reading them, or a recheck of the shown account.
    fn reading_shown(&self) -> bool {
        self.work().any(|job| self.reads_shown(job))
    }

    /// Whether `job` reads, or ends by reading, the shown account's rules.
    fn reads_shown(&self, job: &Job) -> bool {
        match job {
            Job::Survey => true,
            Job::Read(account) | Job::Recheck(account) | Job::FromMessage { account, .. } => {
                Some(account) == self.selected.as_ref()
            }
            Job::Write { .. } => false,
        }
    }

    /// Whether the rows, New and Refresh are held: a change is written or waits, the shown
    /// account's rules are read or wait to be, or the editor is open. The survey that opens the
    /// page asks every account at once and holds the rows until the slowest has answered, since
    /// it ends by reading the shown account; a recheck of another account holds nothing. What the
    /// page draws as held and what the core refuses are this one answer.
    fn held(&self) -> bool {
        self.writing() || self.reading_shown() || self.editor.is_some()
    }

    /// The account rule 3 shows when none is chosen: the first that offers rules, else the first.
    fn choose(&self, senders: &[(AccountId, String)]) -> Option<AccountId> {
        crate::settings_accounts::first_offering(senders, |id| {
            self.offers.get(id) == Some(&RulesOffer::Offered)
        })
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
            transient: RulesOutcome::is_transient(&result),
            result,
        };
        if change == RulesChangeKind::Save {
            match self.editor.as_mut() {
                Some(editor) if !editor.closing => {
                    editor.outcome = Some(outcome);
                    self.outcome = None;
                    return;
                }
                Some(_) => self.close_editor(),
                None => {}
            }
        }
        // On the page there is no editor to find its rule again in.
        let outcome = match outcome.result {
            RulesResult::ChangedElsewhere { .. } => RulesOutcome {
                result: RulesResult::ChangedElsewhere {
                    edited: mailcal_rules::mail_rules::RuleElsewhere::Untouched,
                },
                ..outcome
            },
            _ => outcome,
        };
        self.outcome = Some(outcome);
    }

    /// Closes the editor, the page then giving focus to the rule it was on, or to New.
    fn close_editor(&mut self) {
        if let Some(editor) = self.editor.take() {
            self.focus = editor.original.map(|rule| Focus {
                rule,
                at: editor.editing,
            });
        }
    }

    /// Shows `account`; focus kept for another account's rule is dropped, since it names no row of
    /// this one.
    fn show(&mut self, account: Option<AccountId>) {
        if account != self.selected {
            self.focus = None;
        }
        self.selected = account;
    }

    /// Drops what waited to be done for `account`, which is gone or no longer used for mail: it is
    /// for nobody now.
    fn drop_jobs_of(&mut self, account: &AccountId) {
        self.jobs.retain(|job| match job {
            Job::Read(id)
            | Job::Recheck(id)
            | Job::FromMessage { account: id, .. }
            | Job::Write { account: id, .. } => id != account,
            Job::Survey => true,
        });
    }

    /// Closes an editor open on `account`, which is gone or no longer used for mail; the page says
    /// its rule was not saved.
    fn close_editor_of(&mut self, account: &AccountId) {
        if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.account == *account)
        {
            self.editor = None;
            self.record(RulesChangeKind::Save, RulesResult::AccountGone);
        }
    }

    /// Closes the editor after its rule was written as `saved`, focus going to that rule.
    fn close_editor_saved(&mut self, saved: Option<(MailRule, usize)>) {
        self.editor = None;
        self.focus = saved.map(|(rule, at)| Focus { rule, at: Some(at) });
    }
}

impl<P: Provider> App<P> {
    fn rules_state(&self) -> std::sync::MutexGuard<'_, RulesState> {
        self.rules.lock().expect("rules mutex poisoned")
    }
}

#[cfg(test)]
mod tests;
