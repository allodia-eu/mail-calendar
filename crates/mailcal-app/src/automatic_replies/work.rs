//! The work Settings → Automatic replies queues, run one piece at a time: reading accounts'
//! replies (`docs/automatic-replies.md` rules 1 to 4). Writing is `write`. Every piece ends in
//! [`Surface::AutomaticReplies`], and a read in [`Surface::Notices`] too.

use engine_api::{AccountId, Provider, ProviderError};
use mailcal_rules::{automatic_replies::ReplyFailure, mail_rules::RulesFailure};

use super::{Job, Read, Reading};
use crate::{
    App, Surface,
    settings_accounts::{Unreached, connection},
};

impl<P: Provider> App<P> {
    /// Runs the queued work until none is left. What a host starts when
    /// [`App::automatic_replies_intent`] answers `true`, off its own thread.
    pub async fn run_automatic_replies(&self) {
        // One loop drains the jobs: it owns them from its first job until it finds none left,
        // decided under the lock, so a second start while one runs leaves that one alone.
        let mut owner = false;
        // The Turn off that just ended, whose notice stops running once the next job is taken up.
        let mut turned_off = None;
        loop {
            let ended = turned_off.take();
            let job = {
                let mut state = self.replies_state();
                if !owner && state.running.is_some() {
                    return;
                }
                if let Some(account) = &ended {
                    state.settle_turn_off(account);
                }
                let next = state.jobs.pop_front();
                state.running.clone_from(&next);
                if next.is_none() {
                    state.draining = false;
                }
                if next == Some(Job::ReadAll) {
                    state.read_all_started = (state.clock.0)();
                }
                next
            };
            if ended.is_some() {
                // Whatever the Turn off came to, its notice runs no longer.
                self.observer.surface_changed(Surface::Notices);
            }
            let Some(job) = job else {
                break;
            };
            owner = true;
            self.observer.surface_changed(Surface::AutomaticReplies);
            match job {
                Job::ReadAll => self.read_every_reply().await,
                Job::Read(account) => self.read_reply(&account).await,
                Job::Write { account, change } => {
                    self.write_reply(&account, change).await;
                    turned_off = (change == super::Change::TurnOff).then_some(account);
                }
            }
        }
        self.observer.surface_changed(Surface::AutomaticReplies);
    }

    /// Reads every account used for mail, all at once, and shows one by rule 3 where none is
    /// chosen.
    async fn read_every_reply(&self) {
        let senders = self.accounts.senders();
        let read = senders
            .iter()
            .map(|(id, _)| async move { (id.clone(), self.reading_of(id).await) });
        let readings: Vec<(AccountId, Reading)> = futures::future::join_all(read).await;
        {
            let mut state = self.replies_state();
            for (account, reading) in readings {
                if self.uses_mail(&account) {
                    state.keep(account, reading);
                }
            }
            state.show_by_rule_3(&senders);
        }
        self.after_reads();
    }

    /// Reads `account`'s reply, and keeps what came of it.
    pub(super) async fn read_reply(&self, account: &AccountId) {
        let reading = self.reading_of(account).await;
        // An account removed, or no longer used for mail, while it was read is forgotten.
        if !self.uses_mail(account) {
            self.leave_automatic_replies_account(account);
            return;
        }
        let senders = self.accounts.senders();
        {
            let mut state = self.replies_state();
            state.keep(account.clone(), reading);
            state.show_by_rule_3(&senders);
        }
        self.after_reads();
    }

    /// What happens after any read: the notice is decided again, and the timer set for the next
    /// moment a reply starts or stops being sent.
    fn after_reads(&self) {
        self.schedule_reply_edge();
        self.observer.surface_changed(Surface::Notices);
    }

    async fn reading_of(&self, account: &AccountId) -> Reading {
        let handle = self.account_handle(account).await;
        let provider = match connection(handle.as_ref()) {
            Ok(provider) => provider,
            Err(Unreached::NotKnownYet) => return Reading::NotKnownYet,
            Err(Unreached::NotConnected) => return Reading::NotConnected,
        };
        let Some(vacation) = provider.vacation() else {
            return Reading::NotOffered;
        };
        let read = async {
            let vocabulary = vacation.vocabulary(account).await?;
            let reply = vacation.read_vacation(account).await?;
            Ok::<_, ProviderError>((vocabulary, reply))
        };
        match read.await {
            Ok((vocabulary, reply)) => Reading::Read(Box::new(Read {
                serial: 0,
                reply,
                vocabulary,
            })),
            // A service that was offered and turned out not to be there.
            Err(err) if err.is_item_unavailable() => Reading::NotOffered,
            Err(err) => {
                log::info!(
                    "automatic replies: the server did not answer the reply ({:?})",
                    err.class()
                );
                Reading::Failed {
                    failure: failure(&err),
                    last: None,
                }
            }
        }
    }
}

/// Why a read or a write failed, as the page says it: the classification Settings → Rules says
/// its failures by.
pub(super) fn failure(err: &ProviderError) -> ReplyFailure {
    match crate::rules::failure(err) {
        RulesFailure::Unreachable => ReplyFailure::Unreachable,
        RulesFailure::SignIn => ReplyFailure::SignIn,
        RulesFailure::NotPermitted => ReplyFailure::NotPermitted,
        RulesFailure::StorageFull => ReplyFailure::StorageFull,
        RulesFailure::NotAccepted => ReplyFailure::NotAccepted,
        RulesFailure::Failed => ReplyFailure::Failed,
    }
}

impl super::RepliesState {
    /// After a Turn off of `account`'s reply ended: a reply still on is marked, by its
    /// fingerprint, as one Turn off did not switch off.
    fn settle_turn_off(&mut self, account: &AccountId) {
        match self.readings.get(account).and_then(Reading::known) {
            Some(read) if read.reply.enabled => {
                let fingerprint = super::notice::fingerprint(&read.reply);
                self.turn_off_failed.insert(account.clone(), fingerprint);
            }
            _ => {
                self.turn_off_failed.remove(account);
            }
        }
    }

    /// Keeps what reading `account` came to: a read numbered, a failure keeping the reply last
    /// read for the notice, and a reply seen switched off forgetting its notice's dismissal.
    fn keep(&mut self, account: AccountId, reading: Reading) {
        let reading = match reading {
            Reading::Read(mut read) => {
                self.serial += 1;
                read.serial = self.serial;
                if !read.reply.enabled {
                    self.forget_dismissal(&account);
                }
                Reading::Read(read)
            }
            Reading::Failed { failure, .. } => Reading::Failed {
                failure,
                last: self
                    .readings
                    .get(&account)
                    .and_then(Reading::known)
                    .cloned()
                    .map(Box::new),
            },
            other => other,
        };
        self.readings.insert(account, reading);
    }
}
