//! A draft save that did not reach the server at once: one that waits, one nobody knows the
//! outcome of, and what a drain pass or the person in the Outbox makes of either.

use engine_api::{
    AccountId, ApiError, Draft, DraftPut, DrainOutcome, DrainReport, MailboxRole, PendingOpId,
    PendingOpKind, Provider, ProviderKey,
};

use super::state::UnansweredCopy;
use crate::{
    App, CompositionId, DraftStatus, Surface,
    mail_ops::WriteEnd,
    outbox_ops::{kind_words, refusal_words},
};

/// How many of the newest drafts are looked through for a copy just stored.
const NEWEST_DRAFTS: usize = 200;

impl<P: Provider> App<P> {
    /// Records a save of `digest` that ended in `err`, and answers whether its words are kept in
    /// the outbox. `None` for the words of a queued send: its composer renders them its own way, so
    /// its first save has nothing to compare itself with.
    ///
    /// The queue itself answers "are these words lost?": asked of the store rather than derived
    /// from the error, which would be a second copy of a rule the engine owns. The stored key is
    /// left alone; the drain records its own.
    pub(super) async fn record_unsaved(
        &self,
        composition: &CompositionId,
        account: &AccountId,
        draft: &Draft,
        digest: Option<u64>,
        err: &ApiError,
    ) -> bool {
        let acct = self.account_ordinal(account).await;
        let queued = self.queued_save(account, draft).await;
        let status = match (WriteEnd::of(err), queued) {
            (WriteEnd::Unconfirmed, _) => {
                log::warn!(
                    "drafts[a{acct}]: the draft may have been stored, but the server did not \
                     confirm it; it is not saved again until it is edited, or until the user asks \
                     for it in the Outbox: {err}"
                );
                DraftStatus::Unconfirmed
            }
            (_, Some(op)) => {
                log::info!(
                    "drafts[a{acct}]: the save is queued as write {} until the server can be \
                     reached: {err}",
                    op.get()
                );
                DraftStatus::Queued
            }
            (_, None) => {
                log::warn!("drafts[a{acct}]: the save failed and will not be retried: {err}");
                DraftStatus::Failed
            }
        };
        self.change_composition(composition, |open| {
            if queued.is_some() {
                open.queued = queued;
                open.queued_digest = digest;
            }
            if status == DraftStatus::Unconfirmed {
                open.saved = None;
            }
            // Behind a save that is still on its way, whose copy this one could not name.
            open.unanswered |= status == DraftStatus::Unconfirmed || err.is_queued();
        });
        self.set_draft_status(composition, status);
        // A held save is a row in the Outbox, and one a newer save took the place of leaves it.
        self.rebuild_snapshot().await;
        queued.is_some()
    }

    /// The queued or held save of `draft` sitting in `account`'s outbox, if the failure left one.
    ///
    /// Matched on the `Message-ID`, which every save of one composition shares, so this finds
    /// the op whatever text it carries.
    async fn queued_save(&self, account: &AccountId, draft: &Draft) -> Option<PendingOpId> {
        let queued = self.engine.outbox(account).await.ok()?;
        queued
            .iter()
            .filter(|row| row.kind == Some(PendingOpKind::MailDraftPut))
            .find(|row| {
                serde_json::from_value::<DraftPut>(row.payload.clone())
                    .is_ok_and(|put| put.draft.message_id == draft.message_id)
            })
            .map(|row| row.id)
    }

    /// Tells each composer that is still open what a drain pass made of its waiting save, and
    /// takes the key of a stored one, so the next save supersedes that copy rather than storing a
    /// second one beside it.
    ///
    /// Matched by op id, because that is all a [`DrainedOp`](engine_api::DrainedOp) carries
    /// that names *which* write it was.
    pub(crate) fn record_drained_drafts(&self, report: &DrainReport) {
        for drained in &report.attempted {
            let status = match &drained.outcome {
                DrainOutcome::Parked { .. } => continue,
                DrainOutcome::Succeeded | DrainOutcome::SentNotFiled { .. } => DraftStatus::Saved,
                DrainOutcome::AwaitingConfirmation { .. } => DraftStatus::Unconfirmed,
                DrainOutcome::Failed { .. } | DrainOutcome::Undecodable { .. } => {
                    DraftStatus::Failed
                }
            };
            self.settle_queued_save(drained.id, status, drained.provider_key.clone());
        }
    }

    /// Records what became of the queued save `op`, for the composer it belongs to if that is
    /// still open. One that is held, or waits again, stays its save, so a discard still gives it
    /// up.
    ///
    /// What the server holds is no longer the text the last landed save compared itself with, so
    /// that comparison is dropped: the next save writes, whatever it says.
    pub(crate) fn settle_queued_save(
        &self,
        op: PendingOpId,
        status: DraftStatus,
        key: Option<ProviderKey>,
    ) {
        {
            let mut state = self.drafts.lock().expect("drafts mutex poisoned");
            let Some((composition, open)) = state
                .open
                .iter_mut()
                .find(|(_, open)| open.queued == Some(op))
            else {
                return;
            };
            if !matches!(status, DraftStatus::Unconfirmed | DraftStatus::Queued) {
                open.queued = None;
            }
            open.unanswered |= status == DraftStatus::Unconfirmed;
            open.saved = None;
            if key.is_some() {
                open.key = key;
            }
            let composition = composition.clone();
            state.status.insert(composition, status);
        }
        self.observer.surface_changed(Surface::DraftStatus);
    }

    /// Withdraws the save a discarded composition left waiting or held.
    ///
    /// It would otherwise store the discarded message after its composer is gone, leaving a draft
    /// nothing here can name any more. A refusal means it is on its way or has finished: the
    /// deletion that follows has the key, or the next sync shows the copy.
    pub(super) async fn withdraw_queued_save(&self, account: &AccountId, op: PendingOpId) {
        let what = kind_words(PendingOpKind::MailDraftPut);
        match self.engine.cancel_pending_op(account, op).await {
            Ok(None) => {
                log::info!("drafts: a waiting {what} was withdrawn");
                self.rebuild_snapshot().await;
            }
            Ok(Some(refusal)) => log::info!(
                "drafts: could not withdraw the waiting {what}: {}",
                refusal_words(PendingOpKind::MailDraftPut, refusal)
            ),
            Err(err) => log::warn!("drafts: withdrawing the waiting {what} failed: {err}"),
        }
    }

    /// Takes `copy` off the server, where the last sync listed it among the drafts.
    ///
    /// Gmail gives each stored draft a `Message-ID` of its own, so none matches there and the copy
    /// stays in Drafts (`docs/drafts.md`).
    pub(crate) async fn delete_unanswered_copy(&self, copy: &UnansweredCopy) {
        let account = &copy.account;
        let mailboxes = self.engine.mailboxes(account).await.unwrap_or_default();
        let Some(drafts) = mailboxes
            .into_iter()
            .find(|mailbox| mailbox.role == Some(MailboxRole::Drafts))
        else {
            return;
        };
        let listed = self
            .engine
            .mailbox_window(&[(account.clone(), drafts.id)], NEWEST_DRAFTS)
            .await
            .unwrap_or_default();
        for row in listed {
            if row.mail.message_id.as_ref() == Some(&copy.message_id) {
                self.delete_stored_draft(account, &row.mail.key).await;
            }
        }
    }

    /// Takes the stored copy `key` of a discarded draft off the server.
    pub(super) async fn delete_stored_draft(&self, account: &AccountId, key: &ProviderKey) {
        let Some(acct) = self.account_handle(account).await else {
            return;
        };
        let Some(provider) = acct.providers.first() else {
            return;
        };
        let Err(err) = self.engine.delete_draft(provider, account, key).await else {
            log::info!("drafts: the stored draft was removed");
            return self.refresh_after_write(account).await;
        };
        match WriteEnd::of(&err) {
            // The copy goes when the network is back. Nothing to tell the composer, which has
            // closed.
            WriteEnd::Made | WriteEnd::Waits => {
                log::info!("drafts: removing the stored draft waits for the server: {err}");
            }
            WriteEnd::Unconfirmed => {
                log::warn!(
                    "drafts: the stored draft may have been removed, but the server did not \
                     confirm it; the next sync shows what it holds: {err}"
                );
                self.refresh_after_write(account).await;
            }
            WriteEnd::Refused => {
                log::warn!("drafts: the stored draft was not removed and stays in Drafts: {err}");
            }
        }
    }
}
