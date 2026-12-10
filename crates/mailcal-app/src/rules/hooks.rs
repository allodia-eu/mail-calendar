//! How Settings → Rules is reached from outside the page: its intents, its opening and closing,
//! and what the rest of the app tells it (an account connecting, changing what it is used for,
//! or going), so a page left open follows the accounts.

use std::sync::Arc;

use engine_api::{AccountId, Provider};

use super::{Job, RulesIntent, RulesState, Runner};
use crate::{App, Surface};

impl<P: Provider> App<P> {
    /// Applies `intent`, and signals [`Surface::Rules`]. Returns at once: what reaches the
    /// network is queued, and `true` says nothing runs the queue, so the caller starts
    /// [`App::run_rules`] off its own thread.
    pub fn rules_intent(&self, intent: RulesIntent) -> bool {
        let start = self.apply_rules_intent(intent);
        self.observer.surface_changed(Surface::Rules);
        start
    }

    /// The page was left, or Settings closed: an account that connects from now on is not
    /// asked for its rules until the page opens again.
    pub fn rules_page_closed(&self) {
        self.rules_state().opened = false;
    }

    /// Gives the core what starts [`App::run_rules`] off the caller's thread, for the work it
    /// queues itself: asking an account that connected while the page is open.
    pub fn set_rules_runner(&self, runner: impl Fn() + Send + Sync + 'static) {
        self.rules_state().runner = Some(Runner(Arc::new(runner)));
    }

    /// `account` connected, or what it is used for changed: while the page is open, it is asked
    /// again whether it offers rules, and read again when it is the one shown.
    pub(crate) fn rules_account_changed(&self, account: &AccountId) {
        self.queue_rules(|state| {
            // Closed, it is still asked whether it offers rules, which a row menu's Create rule
            // needs; its rules are read only while the page is open.
            Some(if state.opened {
                Job::Recheck(account.clone())
            } else {
                Job::Offer(account.clone())
            })
        });
    }

    /// Forgets what was read for `account`, which is gone. Shown, the page shows another by rule
    /// 3 at once, and reads it while the page is open.
    pub(crate) fn forget_rules_account(&self, account: &AccountId) {
        let senders = self.accounts.senders();
        self.queue_rules(|state| {
            state.offers.remove(account);
            state.lists.remove(account);
            state.drop_jobs_of(account);
            state.close_editor_of(account);
            if state.selected.as_ref() != Some(account) {
                return None;
            }
            let others: Vec<_> = senders
                .iter()
                .filter(|(id, _)| id != account)
                .cloned()
                .collect();
            state.chosen = false;
            let shown = state.choose(&others);
            state.show(shown);
            let shown = state.selected.clone()?;
            state.opened.then_some(Job::Read(shown))
        });
    }

    /// Queues the job `decide` answers, if any, signals the page, and starts the work through
    /// the runner where nothing runs it yet.
    fn queue_rules(&self, decide: impl FnOnce(&mut RulesState) -> Option<Job>) {
        let (start, runner) = {
            let mut state = self.rules_state();
            let Some(job) = decide(&mut state) else {
                drop(state);
                self.observer.surface_changed(Surface::Rules);
                return;
            };
            let start = state.queue(job);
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
}
