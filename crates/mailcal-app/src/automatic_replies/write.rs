//! Writing an account's reply, guarded by the reply as it was read, and what it came to
//! (`docs/automatic-replies.md` rules 12 and 13). Nothing goes through the outbox.

use engine_api::{
    AccountId, FailureClass, Provider, RulesEffect, VacationPrecondition, VacationResponse,
};
use mailcal_viewmodel::automatic_replies::{ReplyFailure, ReplyResult, ReplyRulesEffect};

use super::{Change, Read, Reading, RepliesState, draft, work::failure};
use crate::App;

impl<P: Provider> App<P> {
    /// Writes `change` to `account`'s reply, and reads it again.
    pub(super) async fn write_reply(&self, account: &AccountId, change: Change) {
        // A change taken up after its account went is for nobody.
        if !self.uses_mail(account) {
            self.leave_automatic_replies_account(account);
            return;
        }
        let zone = self.active_zone();
        let planned = self.replies_state().planned(account, change, &zone);
        let Some((base, reply)) = planned else {
            // Nothing to write any more: the form went with its account, or the reply was read
            // switched off meanwhile, which is what Turn off asked for.
            if change == Change::Save {
                self.replies_state()
                    .record(account, change, ReplyResult::AccountGone);
            }
            return;
        };
        // A Turn off writes the reply as read, which the server judges; a Save is refused here as
        // the form refuses it.
        if change == Change::Save && draft::refusal(&base.vocabulary, &reply).is_some() {
            let failure = ReplyFailure::NotAccepted;
            self.replies_state()
                .record(account, change, ReplyResult::Refused { failure });
            return;
        }
        let handle = self.account_handle(account).await;
        let Some(vacation) = handle
            .as_ref()
            .and_then(|handle| handle.providers.first())
            .and_then(|provider| provider.vacation())
        else {
            let failure = ReplyFailure::Unreachable;
            self.replies_state()
                .record(account, change, ReplyResult::Refused { failure });
            return;
        };
        let written = vacation
            .set_vacation(
                account,
                VacationPrecondition::IfUnchanged(&base.reply),
                &reply,
            )
            .await;
        drop(handle);
        if !self.uses_mail(account) {
            self.leave_automatic_replies_account(account);
            return;
        }
        let result = match written {
            Ok(receipt) => ReplyResult::Saved {
                rules: rules_effect(receipt.rules),
            },
            Err(err) if err.class() == FailureClass::Conflict => ReplyResult::ChangedElsewhere,
            Err(err) if err.requires_confirmation() => {
                log::info!("automatic replies: a write went unanswered and may have been made");
                ReplyResult::MayHaveSaved
            }
            Err(err) => {
                log::info!(
                    "automatic replies: the server refused a write ({:?})",
                    err.class()
                );
                let failure = failure(&err);
                self.replies_state()
                    .record(account, change, ReplyResult::Refused { failure });
                return;
            }
        };
        self.read_reply(account).await;
        let mut state = self.replies_state();
        state.settle_form(account, change, &result, &reply);
        state.record(account, change, result);
    }
}

/// Whether `read` holds what was `written`: the parts the form changes.
fn landed(read: &VacationResponse, written: &VacationResponse) -> bool {
    read.enabled == written.enabled
        && read.window == written.window
        && read.reply == written.reply
        && read.audience == written.audience
}

/// What the receipt says the write did to the account's own rules, where it did something.
fn rules_effect(effect: RulesEffect) -> Option<ReplyRulesEffect> {
    match effect {
        RulesEffect::Deactivated => Some(ReplyRulesEffect::SwitchedOff),
        RulesEffect::StillDeactivated => Some(ReplyRulesEffect::StillOff),
        RulesEffect::Unknown => Some(ReplyRulesEffect::Unknown),
        _ => None,
    }
}

impl RepliesState {
    /// What `change` writes to `account`'s reply, on the reply it is guarded by: the form's reply
    /// on the reply the form works on, so a change made elsewhere since is the engine's guard's
    /// to answer; or the reply as last read, switched off.
    fn planned(
        &self,
        account: &AccountId,
        change: Change,
        zone: &engine_api::TimeZoneId,
    ) -> Option<(Box<Read>, VacationResponse)> {
        match change {
            Change::Save => {
                let draft = self.draft.as_ref().filter(|d| d.account == *account)?;
                Some((draft.base.clone(), draft.reply(zone)?))
            }
            Change::TurnOff => {
                let read = self.readings.get(account).and_then(Reading::known)?;
                read.reply
                    .enabled
                    .then(|| (Box::new(read.clone()), read.reply.clone().turned_off()))
            }
        }
    }

    /// Puts the form where a write of `written` that came to `result` leaves it, the reply read
    /// again since. Saved, the form shows the reply as read, and is let go where it could not be
    /// read again, so it never offers what was saved as a change still to make; perhaps saved, the
    /// same where the read shows it landed. Otherwise it keeps what was typed on the reply read
    /// since: changed elsewhere, or not landed, the next Save replaces that; after a Turn off, the
    /// form follows the switch as read unless it was changed there.
    fn settle_form(
        &mut self,
        account: &AccountId,
        change: Change,
        result: &ReplyResult,
        written: &VacationResponse,
    ) {
        let read = self
            .readings
            .get(account)
            .and_then(|reading| match reading {
                Reading::Read(read) => Some(read.clone()),
                _ => None,
            });
        let Some(form) = self.draft.as_ref().filter(|d| d.account == *account) else {
            return;
        };
        let saved = match result {
            ReplyResult::Saved { .. } => true,
            ReplyResult::MayHaveSaved => read
                .as_ref()
                .is_none_or(|read| landed(&read.reply, written)),
            _ => false,
        };
        let touched = form.touched();
        match read {
            Some(read) if change == Change::Save && saved => self.form_on(account.clone(), &read),
            None if change == Change::Save && saved => self.draft = None,
            Some(read) if touched => {
                let seeds = &mut self.seeds;
                if let Some(form) = self.draft.as_mut() {
                    form.rebase(read, || {
                        *seeds += 1;
                        *seeds
                    });
                }
            }
            Some(read) => self.form_on(account.clone(), &read),
            None => {}
        }
    }
}
