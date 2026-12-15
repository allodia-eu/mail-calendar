//! Settings → Labels (`docs/labels.md`): each account's labels as the store holds them, kept here
//! so the page is drawn from memory on every signal and read again when it opens, and the
//! changes, one at a time, off the caller's thread.
//!
//! Reading needs no connection (the list is the store's), so the work is small: which accounts
//! offer labels, each account's labels with what waits in the outbox, and a change.
//!
//! **Privacy.** Label names are the person's data. Nothing here logs them, nor an account's id,
//! which holds its address (`docs/logging.md`).

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use engine_api::{AccountId, LabelChange, LabelSupport, Provider};
use mailcal_viewmodel::{
    labels::{LabelLook, LabelPaletteEntry},
    labels_page::{LabelChangeKind, LabelsOffer, LabelsOutcome, LabelsResult},
};

pub(crate) mod check;
mod drained;
mod hooks;
mod intent;
mod view;
mod work;
mod write;

pub use intent::LabelsIntent;

use crate::App;

/// An account's labels as the store held them when last read.
#[derive(Debug, Clone)]
struct Listed {
    support: LabelSupport,
    /// Sorted by name.
    looks: Vec<LabelLook>,
    /// The colours a change may use.
    colours: Vec<LabelPaletteEntry>,
    /// Changes that wait in the outbox, oldest first.
    queued: Vec<LabelChange>,
}

impl Listed {
    /// The label ids a queued change is to.
    fn waiting(&self, id: &str) -> bool {
        self.queued.iter().any(|change| {
            change
                .target()
                .is_some_and(|target| target.to_string() == id)
        })
    }

    /// The names of the labels asked for and not made yet.
    fn creating(&self) -> Vec<String> {
        self.queued
            .iter()
            .filter_map(|change| match change {
                LabelChange::Create { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect()
    }
}

/// What reading an account's labels came to.
#[derive(Debug, Clone)]
enum Listing {
    NotKnownYet,
    NotConnected,
    NotOffered,
    Failed,
    Listed(Box<Listed>),
}

/// A change to the labels, by the label id's text.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    Create {
        name: String,
        colour: Option<String>,
    },
    Rename {
        label: String,
        name: String,
    },
    Recolour {
        label: String,
        colour: Option<String>,
    },
    Delete {
        label: String,
    },
}

impl Change {
    fn kind(&self) -> LabelChangeKind {
        match self {
            Self::Create { .. } => LabelChangeKind::Create,
            Self::Rename { .. } => LabelChangeKind::Rename,
            Self::Recolour { .. } => LabelChangeKind::Recolour,
            Self::Delete { .. } => LabelChangeKind::Delete,
        }
    }

    /// The label the change is to, `None` for a create.
    fn label(&self) -> Option<&str> {
        match self {
            Self::Create { .. } => None,
            Self::Rename { label, .. } | Self::Recolour { label, .. } | Self::Delete { label } => {
                Some(label)
            }
        }
    }
}

/// A piece of work, run one at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Job {
    /// Asks every account whether it offers labels, then reads the shown account's.
    Survey,
    /// Asks one account again, after it connected or what it is used for changed.
    Recheck(AccountId),
    Read(AccountId),
    Write {
        account: AccountId,
        change: Change,
    },
}

/// What starts [`App::run_labels`] off the caller's thread, for work the core queues itself.
#[derive(Clone)]
struct Runner(Arc<dyn Fn() + Send + Sync>);

impl core::fmt::Debug for Runner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Runner")
    }
}

/// Settings → Labels, as the app holds it.
#[derive(Debug, Default)]
pub(crate) struct LabelsState {
    selected: Option<AccountId>,
    offers: HashMap<AccountId, LabelsOffer>,
    lists: HashMap<AccountId, Listing>,
    jobs: VecDeque<Job>,
    running: Option<Job>,
    /// Whether a run is draining the jobs; a job queued meanwhile is run by it.
    draining: bool,
    /// Whether the page has opened, so an account that connects later is asked too.
    opened: bool,
    /// Whether the person chose the account shown; until then the first that offers labels is.
    chosen: bool,
    runner: Option<Runner>,
    outcome: Option<LabelsOutcome>,
    outcome_serial: u64,
    /// The colour chosen for a label queued to be made where this device keeps colours, by
    /// account and name, until the pass that makes it keeps it.
    queued_colours: HashMap<(AccountId, String), String>,
}

impl LabelsState {
    /// Queues `job` unless it is queued or running already; `true` when nothing drains the jobs,
    /// so the caller must start [`App::run_labels`].
    fn queue(&mut self, job: Job) -> bool {
        if self.running.as_ref() != Some(&job) && !self.jobs.contains(&job) {
            self.jobs.push_back(job);
        }
        !std::mem::replace(&mut self.draining, true)
    }

    fn work(&self) -> impl Iterator<Item = &Job> {
        self.running.iter().chain(&self.jobs)
    }

    /// Whether a change is being written or waits to be.
    fn writing(&self) -> bool {
        self.work().any(|job| matches!(job, Job::Write { .. }))
    }

    /// Whether the shown account's labels are being read, or wait to be.
    fn reading_shown(&self) -> bool {
        self.work().any(|job| match job {
            Job::Survey => true,
            Job::Read(account) | Job::Recheck(account) => Some(account) == self.selected.as_ref(),
            Job::Write { .. } => false,
        })
    }

    /// Whether the rows and New are held. What the page draws as held and what the core refuses
    /// are this one answer.
    fn held(&self) -> bool {
        self.writing() || self.reading_shown()
    }

    /// The account shown when none is chosen: the first that offers labels, else the first.
    fn choose(&self, senders: &[(AccountId, String)]) -> Option<AccountId> {
        crate::settings_accounts::first_offering(senders, |id| {
            self.offers.get(id) == Some(&LabelsOffer::Offered)
        })
    }

    fn listed(&self, account: &AccountId) -> Option<&Listed> {
        match self.lists.get(account)? {
            Listing::Listed(listed) => Some(listed),
            _ => None,
        }
    }

    /// Records what a change came to, in one place only, so no client says it twice.
    fn record(&mut self, change: LabelChangeKind, result: LabelsResult) {
        self.outcome_serial += 1;
        self.outcome = Some(LabelsOutcome {
            serial: self.outcome_serial,
            change,
            transient: LabelsOutcome::is_transient(result),
            result,
        });
    }

    /// Drops what waited to be done for `account`, which is gone or no longer used for mail.
    fn drop_jobs_of(&mut self, account: &AccountId) {
        self.jobs.retain(|job| match job {
            Job::Read(id) | Job::Recheck(id) | Job::Write { account: id, .. } => id != account,
            Job::Survey => true,
        });
    }
}

impl<P: Provider> App<P> {
    fn labels_state(&self) -> std::sync::MutexGuard<'_, LabelsState> {
        self.labels_settings.lock().expect("labels mutex poisoned")
    }
}

#[cfg(test)]
mod tests;
