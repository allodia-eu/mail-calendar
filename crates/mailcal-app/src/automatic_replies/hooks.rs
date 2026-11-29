//! How Settings → Automatic replies is reached: its intents, the moments every reply is read
//! again (an account connecting, the app returning to the foreground, the page opening), and an
//! account going. What the page draws as held is refused here by the same answers
//! (`docs/waiting.md` rule 2).

use std::{sync::Arc, time::Duration};

use engine_api::{AccountId, Provider};

use super::{
    AutomaticRepliesIntent, Change, Job, Reading, RepliesState, Runner, Timer, draft::Draft,
};
use crate::{App, Surface};

/// How long after the last read of every reply the foreground reads them all again.
pub(super) const FOREGROUND_READ_AFTER: Duration = Duration::from_mins(5);

impl<P: Provider> App<P> {
    /// Applies `intent`, and signals [`Surface::AutomaticReplies`]. Returns at once: what
    /// reaches the network is queued, and `true` says nothing runs the queue, so the caller
    /// starts [`App::run_automatic_replies`] off its own thread.
    pub fn automatic_replies_intent(&self, intent: AutomaticRepliesIntent) -> bool {
        let turning_off = matches!(intent, AutomaticRepliesIntent::TurnOff { .. });
        let start = self.apply_replies_intent(intent);
        self.observer.surface_changed(Surface::AutomaticReplies);
        if turning_off {
            // Its notice runs from now.
            self.observer.surface_changed(Surface::Notices);
        }
        start
    }

    fn apply_replies_intent(&self, intent: AutomaticRepliesIntent) -> bool {
        let senders = self.accounts.senders();
        let zone = self.active_zone();
        let mut state = self.replies_state();
        match intent {
            AutomaticRepliesIntent::Opened => {
                if state.selected.is_none() {
                    state.selected = senders.first().map(|(id, _)| id.clone());
                }
                state.queue(Job::ReadAll)
            }
            AutomaticRepliesIntent::SelectAccount { account } => {
                if state.picker_held(&zone) {
                    return false;
                }
                let Some(account) = senders
                    .into_iter()
                    .map(|(id, _)| id)
                    .find(|id| id.as_str() == account)
                else {
                    return false;
                };
                state.chosen = true;
                state.selected = Some(account.clone());
                state.follow_reads();
                let unread = matches!(
                    state.readings.get(&account),
                    None | Some(Reading::NotKnownYet)
                );
                unread && state.queue(Job::Read(account))
            }
            AutomaticRepliesIntent::Refresh => match state.selected.clone() {
                Some(account) if !state.held() => state.queue(Job::Read(account)),
                _ => false,
            },
            AutomaticRepliesIntent::Change(change) => {
                if !state.fields_held()
                    && let Some(draft) = state.draft.as_mut()
                {
                    draft.apply(change, &zone);
                }
                false
            }
            AutomaticRepliesIntent::Save => {
                let ready = !state.held()
                    && state.draft.as_ref().is_some_and(|draft| {
                        draft.changed(&zone)
                            && draft.reply(&zone).is_some_and(|reply| {
                                super::draft::refusal(&draft.base.vocabulary, &reply).is_none()
                            })
                    });
                match state.draft.as_ref().map(|draft| draft.account.clone()) {
                    Some(account) if ready => state.queue(Job::Write {
                        account,
                        change: Change::Save,
                    }),
                    _ => false,
                }
            }
            AutomaticRepliesIntent::Discard => {
                // Back to the reply as last read, which a re-read may have moved past the one the
                // form was working on.
                if !state.held()
                    && let Some(draft) = state.draft.as_ref()
                {
                    let account = draft.account.clone();
                    let read = state
                        .readings
                        .get(&account)
                        .and_then(Reading::known)
                        .map_or_else(|| (*draft.base).clone(), Clone::clone);
                    state.form_on(account, &read);
                }
                false
            }
            AutomaticRepliesIntent::TurnOff { account } => {
                let Some((account, _)) = senders.into_iter().find(|(id, _)| id.as_str() == account)
                else {
                    return false;
                };
                let on = state
                    .readings
                    .get(&account)
                    .and_then(Reading::known)
                    .is_some_and(|read| read.reply.enabled);
                if !on {
                    return false;
                }
                // Asked again, it has not failed yet. A Save of the same reply waiting or being
                // written goes first, and this switches off what it leaves.
                state.turn_off_failed.remove(&account);
                state.queue(Job::Write {
                    account,
                    change: Change::TurnOff,
                })
            }
        }
    }

    /// Gives the core what starts [`App::run_automatic_replies`] off the caller's thread, for the
    /// reads it queues itself, and starts what waited for one.
    pub fn set_automatic_replies_runner(&self, runner: impl Fn() + Send + Sync + 'static) {
        let runner = Runner(Arc::new(runner));
        let start = {
            let mut state = self.replies_state();
            state.runner = Some(runner.clone());
            !state.jobs.is_empty() && !std::mem::replace(&mut state.draining, true)
        };
        if start {
            (runner.0)();
        }
    }

    /// Gives the core what wakes it after a delay, for the next moment a reply starts or stops
    /// being sent: it calls [`App::automatic_replies_timer_fired`] with the generation it was
    /// given.
    pub fn set_automatic_replies_timer(
        &self,
        timer: impl Fn(Duration, u64) + Send + Sync + 'static,
    ) {
        self.replies_state().timer = Some(Timer(Arc::new(timer)));
        self.schedule_reply_edge();
    }

    /// The app returned to the foreground: every account's reply is read again, unless the last
    /// read of every reply started less than five minutes ago. Either way the notice
    /// is decided again, and the timer asked for again where the device slept past what it
    /// counted.
    pub fn automatic_replies_foregrounded(&self) {
        self.queue_replies(|state| {
            let now = (state.clock.0)();
            let recent = state
                .read_all_started
                .zip(now)
                .and_then(|(started, now)| super::dates::until(started, now))
                .is_some_and(|since| since < FOREGROUND_READ_AFTER);
            (!recent).then_some(Job::ReadAll)
        });
        self.schedule_reply_edge();
        self.observer.surface_changed(Surface::Notices);
    }

    /// `account` connected, or what it is used for changed: its reply is read again.
    pub(crate) fn automatic_replies_account_changed(&self, account: &AccountId) {
        self.queue_replies(|_| Some(Job::Read(account.clone())));
    }

    /// Forgets what was read and dismissed for `account`, which is gone.
    pub(crate) fn forget_automatic_replies_account(&self, account: &AccountId) {
        let senders = self.accounts.senders();
        self.queue_replies(|state| {
            state.readings.remove(account);
            state.drop_jobs_of(account);
            state.forget_dismissal(account);
            if state
                .draft
                .as_ref()
                .is_some_and(|draft| draft.account == *account)
            {
                state.draft = None;
            }
            if state.selected.as_ref() == Some(account) {
                state.chosen = false;
                let others: Vec<_> = senders
                    .into_iter()
                    .filter(|(id, _)| id != account)
                    .collect();
                state.show_by_rule_3(&others);
            }
            None
        });
        self.schedule_reply_edge();
        self.observer.surface_changed(Surface::Notices);
    }

    /// Lets go of `account`, which is no longer used for mail: what was read and waits for it, and
    /// the form on it, which, holding a change, the page says was not saved. The page shows
    /// another account by rule 3.
    pub(super) fn leave_automatic_replies_account(&self, account: &AccountId) {
        let senders = self.accounts.senders();
        let zone = self.active_zone();
        {
            let mut state = self.replies_state();
            state.readings.remove(account);
            state.turn_off_failed.remove(account);
            state.drop_jobs_of(account);
            if let Some(draft) = state.draft.take_if(|draft| draft.account == *account)
                && draft.changed(&zone)
            {
                state.record(account, Change::Save, super::ReplyResult::AccountGone);
            }
            state.show_by_rule_3(&senders);
        }
        self.schedule_reply_edge();
        self.observer.surface_changed(Surface::Notices);
        self.observer.surface_changed(Surface::AutomaticReplies);
    }

    /// Queues the job `decide` answers, if any, signals the page, and starts the work through
    /// the runner where nothing runs it yet.
    fn queue_replies(&self, decide: impl FnOnce(&mut RepliesState) -> Option<Job>) {
        let (start, runner) = {
            let mut state = self.replies_state();
            let Some(job) = decide(&mut state) else {
                drop(state);
                self.observer.surface_changed(Surface::AutomaticReplies);
                return;
            };
            let start = state.queue(job);
            if start && state.runner.is_none() {
                // Nothing would run it: it waits for the runner, or the next intent's run.
                state.draining = false;
            }
            (start, state.runner.clone())
        };
        self.observer.surface_changed(Surface::AutomaticReplies);
        if start && let Some(Runner(run)) = runner {
            run();
        }
    }
}

impl RepliesState {
    /// Whether the account picker is held: a change to the shown reply is written or waits, or
    /// the form holds a change not saved.
    pub(super) fn picker_held(&self, zone: &engine_api::TimeZoneId) -> bool {
        self.fields_held() || self.draft.as_ref().is_some_and(|draft| draft.changed(zone))
    }

    /// Keeps the account the person chose while it is used for mail, else shows the first that
    /// offers a reply, else the first (rule 3); never away from a change not saved.
    pub(super) fn show_by_rule_3(&mut self, senders: &[(AccountId, String)]) {
        let present = self
            .selected
            .clone()
            .filter(|id| senders.iter().any(|(sender, _)| sender == id));
        if present.is_none() {
            self.chosen = false;
        }
        let touched = self.draft.as_ref().is_some_and(Draft::touched);
        let kept = present.filter(|_| self.chosen || touched || self.fields_held());
        let shown = kept.or_else(|| {
            crate::settings_accounts::first_offering(senders, |id| {
                self.readings
                    .get(id)
                    .is_some_and(|reading| reading.offer() == super::ReplyOffer::Offered)
            })
        });
        self.selected = shown;
        self.follow_reads();
    }

    /// Puts the form on the shown account's reply as last read, unless it holds a change to that
    /// account's reply not saved: a Save of it is guarded by the reply it was made on, so a change
    /// made elsewhere meanwhile is answered as one rather than written over.
    pub(super) fn follow_reads(&mut self) {
        let Some(account) = self.selected.clone() else {
            self.draft = None;
            return;
        };
        let Some(read) = self.shown().cloned() else {
            if self.draft.as_ref().is_some_and(|d| d.account != account) {
                self.draft = None;
            }
            return;
        };
        let keep = self.draft.as_ref().is_some_and(|draft| {
            draft.account == account && (draft.base.serial == read.serial || draft.touched())
        });
        if !keep {
            self.form_on(account, &read);
        }
    }
}
