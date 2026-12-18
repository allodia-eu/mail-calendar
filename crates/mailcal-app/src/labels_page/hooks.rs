//! How Settings → Labels is reached from outside the page: its intents, its opening and closing,
//! and what the rest of the app tells it (an account connecting, changing what it is used for,
//! going, or a queued change landing), so a page left open follows the accounts.

use std::sync::Arc;

use engine_api::{AccountId, Provider};

use super::{Change, Job, LabelsIntent, LabelsState, Runner};
use crate::{App, Surface};

impl<P: Provider> App<P> {
    /// Applies `intent`, and signals [`Surface::Labels`]. Returns at once: what reaches the
    /// store or the network is queued, and `true` says nothing runs the queue, so the caller
    /// starts [`App::run_labels`] off its own thread.
    pub fn labels_intent(&self, intent: LabelsIntent) -> bool {
        let start = self.apply_labels_intent(intent);
        self.observer.surface_changed(Surface::Labels);
        start
    }

    fn apply_labels_intent(&self, intent: LabelsIntent) -> bool {
        let senders = self.accounts.senders();
        let mut state = self.labels_state();
        match intent {
            LabelsIntent::Opened => {
                state.opened = true;
                // An outcome made while the page was closed (a name refused in a picker) is
                // that surface's, and was acted on there.
                state.outcome = None;
                state.queue(Job::Survey)
            }
            LabelsIntent::SelectAccount { account } => {
                let Some((id, _)) = senders.iter().find(|(id, _)| id.as_str() == account) else {
                    return false;
                };
                if state.writing() || state.selected.as_ref() == Some(id) {
                    return false;
                }
                state.chosen = true;
                state.selected = Some(id.clone());
                state.queue(Job::Read(id.clone()))
            }
            LabelsIntent::Refresh => match state.selected.clone() {
                Some(account) => state.queue(Job::Read(account)),
                None => false,
            },
            intent => {
                let Some(account) = state.selected.clone() else {
                    return false;
                };
                let Some(change) = state.change_of(&account, intent) else {
                    return false;
                };
                state.queue(Job::Write { account, change })
            }
        }
    }

    /// The page was left, or Settings closed: an account that connects from now on is not asked
    /// for its labels until the page opens again.
    pub fn labels_page_closed(&self) {
        self.labels_state().opened = false;
    }

    /// Gives the core what starts [`App::run_labels`] off the caller's thread, for the work it
    /// queues itself: asking an account that connected while the page is open.
    pub fn set_labels_runner(&self, runner: impl Fn() + Send + Sync + 'static) {
        self.labels_state().runner = Some(Runner(Arc::new(runner)));
    }

    /// `account` connected, or what it is used for changed: while the page is open, it is asked
    /// again whether it offers labels.
    pub(crate) fn labels_account_changed(&self, account: &AccountId) {
        self.queue_labels(|state| {
            state.offers.remove(account);
            state.lists.remove(account);
            state.opened.then(|| Job::Recheck(account.clone()))
        });
    }

    /// Forgets what was read for `account`, which is gone. Shown, the page shows another at once,
    /// and reads it while the page is open.
    pub(crate) fn forget_labels_account(&self, account: &AccountId) {
        let senders: Vec<_> = self
            .accounts
            .senders()
            .into_iter()
            .filter(|(id, _)| id != account)
            .collect();
        self.queue_labels(|state| {
            state.offers.remove(account);
            state.lists.remove(account);
            state.drop_jobs_of(account);
            if state.selected.as_ref() != Some(account) {
                return None;
            }
            state.chosen = false;
            state.selected = state.choose(&senders);
            let shown = state.selected.clone()?;
            state.opened.then_some(Job::Read(shown))
        });
    }

    /// A queued change to `account`'s labels landed or was settled: the page reads it again.
    pub(crate) fn labels_changed_by_outbox(&self, account: &AccountId) {
        self.labels_stored(account);
    }

    /// A mail sync of `account` ended, and stored the account's list of labels as it went: the
    /// page reads it again, so one opened before the first sync does not say the account has none.
    pub(crate) fn labels_account_synced(&self, account: &AccountId) {
        self.labels_stored(account);
    }

    /// The store may hold a newer list of `account`'s labels: the page shows it if it shows that
    /// account, and the picker and the rows follow the signal.
    fn labels_stored(&self, account: &AccountId) {
        self.queue_labels(|state| {
            (state.opened && state.selected.as_ref() == Some(account))
                .then(|| Job::Read(account.clone()))
        });
    }

    /// Queues the job `decide` answers, if any, signals the page, and starts the work through the
    /// runner where nothing runs it yet.
    fn queue_labels(&self, decide: impl FnOnce(&mut LabelsState) -> Option<Job>) {
        let (start, runner) = {
            let mut state = self.labels_state();
            let Some(job) = decide(&mut state) else {
                drop(state);
                self.observer.surface_changed(Surface::Labels);
                return;
            };
            let start = state.queue(job);
            if start && state.runner.is_none() {
                // Nothing would run it: it waits for the next intent's run.
                state.draining = false;
            }
            (start, state.runner.clone())
        };
        self.observer.surface_changed(Surface::Labels);
        if start && let Some(Runner(run)) = runner {
            run();
        }
    }
}

impl LabelsState {
    /// The change `intent` asks for on `account`'s shown labels, or `None` while the page is
    /// held, for a label that is not shown or one a change waits on, and for a colour the account
    /// does not offer.
    fn change_of(&self, account: &AccountId, intent: LabelsIntent) -> Option<Change> {
        if self.held() {
            return None;
        }
        let listed = self.listed(account)?;
        let offered = |colour: &Option<String>| {
            colour.as_ref().is_none_or(|hex| {
                listed
                    .colours
                    .iter()
                    .any(|entry| entry.colour.eq_ignore_ascii_case(hex))
            })
        };
        let free = |label: &str| {
            listed.looks.iter().any(|look| look.id == label) && !listed.waiting(label)
        };
        match intent {
            LabelsIntent::Create { name, colour } if offered(&colour) => {
                Some(Change::Create { name, colour })
            }
            LabelsIntent::Rename { label, name } if free(&label) => {
                Some(Change::Rename { label, name })
            }
            LabelsIntent::Recolour { label, colour } if free(&label) && offered(&colour) => {
                Some(Change::Recolour { label, colour })
            }
            LabelsIntent::Delete { label } if free(&label) => Some(Change::Delete { label }),
            _ => None,
        }
    }
}
