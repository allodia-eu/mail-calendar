//! Keeping the message being composed on the server: saving one, discarding one, and the
//! per-composition record that joins the two.
//!
//! The rules are in `docs/drafts.md`; two of them decide almost everything here. The stored
//! copy is named by the **key the provider answered with**, because the IMAP and JMAP adapters
//! move it on every re-save, Graph's when it writes the draft anew, and Gmail's moves the
//! `Message-ID` instead. And the save is the one
//! mail write this app repeats on purpose, which is why every save of one composition carries
//! the same `Message-ID`: that is what the engine keys the queued op's resource on, so a fresh
//! one per save would leave each save queued *beside* the last rather than superseding it.
//!
//! **Privacy.** A draft is the user's mail. Nothing here logs its content; counts, ids and
//! classes only (`docs/logging.md`).

use core::time::Duration;
use std::sync::Arc;

use engine_api::{
    AccountId, Draft, EmailAddress, MessageIdHeader, MessageMetadata, Provider, ProviderKey,
    PutDraftOutcome,
};
use mailcal_composer::ComposerDocument;
use mailcal_rules::parse_addresses;

use crate::{
    App, ComposerBlob, CompositionId, DraftStatus, DraftsIntent, Surface, ai::AiWorkKey,
    draft_ops::digest::digest, helpers::new_message_id, mail_compose::rich_draft,
};

mod digest;
mod from_outbox;
pub(crate) mod importance;
pub(crate) mod moved;
mod open;
mod queued;
mod reopen;
mod resume;
mod state;

pub use open::{ComposeOrigin, ComposePrefill};
use state::Composition;
pub(crate) use state::{DraftState, Threading, UnansweredCopy};

/// How long a composer sits untouched before its draft is saved.
///
/// The core's constant rather than each client's, so the four cannot disagree about it. A
/// client restarts the interval on every keystroke: the trigger is the pause, not the clock,
/// so someone still typing is never made to wait on an upload (`docs/drafts.md`).
pub const DRAFT_AUTOSAVE_IDLE: Duration = Duration::from_secs(30);

impl<P: Provider> App<P> {
    /// Routes one [`DraftsIntent`] to its handler.
    pub(crate) async fn dispatch_drafts(&self, intent: DraftsIntent) {
        match intent {
            DraftsIntent::Save {
                composition,
                from,
                to,
                cc,
                bcc,
                subject,
                document,
                blobs,
                then_close,
            } => {
                self.save_draft(&composition, from, to, cc, bcc, subject, document, blobs)
                    .await;
                if then_close {
                    self.close_composition(&composition);
                }
            }
            DraftsIntent::Discard { composition } => {
                if let Some(copy) = self.discard_draft(&composition).await {
                    self.refresh_after_write(&copy.account).await;
                    self.delete_unanswered_copy(&copy).await;
                }
            }
            DraftsIntent::Close { composition } => self.close_composition(&composition),
        }
    }

    /// How `composition`'s most recent save ended, for its composer's quiet hint.
    ///
    /// A [`Surface::DraftStatus`] signal says that *some* composition's save moved, not
    /// which, so every open composer re-pulls its own. One that has saved nothing yet, and
    /// one that has closed, both read [`DraftStatus::Idle`]: never another composer's state.
    #[must_use]
    pub fn draft_status(&self, composition: &CompositionId) -> DraftStatus {
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .status
            .get(composition)
            .copied()
            .unwrap_or_default()
    }

    /// Whether `composition` has a copy on the server, or a save queued for one: what a
    /// composer's Discard would remove, and so whether it has anything to ask about.
    #[must_use]
    pub fn draft_is_stored(&self, composition: &CompositionId) -> bool {
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .open
            .get(composition)
            .is_some_and(|open| open.key.is_some() || open.queued.is_some())
    }

    /// Stores the composer's content in the account's Drafts folder, replacing what this
    /// composition's previous save left there.
    #[allow(clippy::too_many_arguments)]
    async fn save_draft(
        &self,
        composition: &CompositionId,
        from: Option<AccountId>,
        to: String,
        cc: String,
        bcc: String,
        subject: String,
        document: ComposerDocument,
        blobs: Vec<ComposerBlob>,
    ) {
        // One save at a time: see `DraftState::save`.
        let gate = Arc::clone(&self.drafts.lock().expect("drafts mutex poisoned").save);
        let _saving = gate.lock().await;
        // Read after the wait: a discard can land while this save queues behind another.
        if self.is_finished(composition) {
            return log::info!("drafts: a save after the discard was dropped");
        }
        // An account already carrying this draft wins over the composer's dropdown: see
        // `Composition::account`.
        let account = match self.composition_account(composition) {
            Some(account) => account,
            None => match from.or_else(|| self.compose_account()) {
                Some(account) => account,
                None => return self.fail_draft(composition, "no account to save a draft to"),
            },
        };
        let Some(identity) = self.account_identity(&account).await else {
            return self.fail_draft(composition, "the account to save to is not configured");
        };
        let message_id = self.composition_message_id(composition, &account);
        let Some(message_id) = message_id else {
            return self.fail_draft(composition, "could not mint a Message-ID for the draft");
        };
        let pictures = self.composition_pictures(Some(composition));
        let Some(draft) = build(
            message_id, &identity, &to, &cc, &bcc, subject, document, blobs, &pictures,
        ) else {
            return self.fail_draft(composition, "the draft could not be rendered");
        };
        let draft = self.with_composition(Some(composition), draft);
        let metadata = self.draft_metadata(composition);

        // Nothing changed since the last save, so there is nothing to write. Still "saved":
        // what the user asked to keep is on the server (`docs/drafts.md`).
        let digest = digest(&draft, &metadata);
        if self.already_saved(composition, digest) {
            return self.set_draft_status(composition, DraftStatus::Saved);
        }

        // Nor is one the server never confirmed stored a second time because a composer closed or
        // sat idle: the Outbox asks the person, and only other words take its place.
        if self.is_held(composition, digest) {
            return self.set_draft_status(composition, DraftStatus::Unconfirmed);
        }

        self.set_draft_status(composition, DraftStatus::Saving);
        let replacing = self.composition_key(composition);
        let acct = self.account_ordinal(&account).await;
        match self
            .put_draft(&account, &draft, replacing.as_ref(), &metadata)
            .await
        {
            Some(Ok(saved)) => {
                log::info!("drafts[a{acct}]: the draft is saved on the server");
                let kept = Some(&saved.kept);
                self.drafted_save_settled(&account, &draft.message_id, &metadata, kept);
                self.record_save(composition, saved.key, digest);
                self.set_draft_status(composition, DraftStatus::Saved);
                // So the Drafts folder shows what was just put in it.
                self.refresh_after_write(&account).await;
            }
            Some(Err(err)) => {
                if self
                    .record_unsaved(composition, &account, &draft, Some(digest), &err)
                    .await
                {
                    self.drafted_save_settled(&account, &draft.message_id, &metadata, None);
                }
            }
            None => self.fail_draft(composition, "the account has no provider to save through"),
        }
    }

    /// Removes this composition's stored draft and forgets the composition.
    ///
    /// Also what an accepted send calls, because a sent message's draft is exactly a stored
    /// copy nobody wants any more ([`send_draft`](Self::send_draft)).
    ///
    /// Answers with the copy a save may have left under an unknown key, which only a sync can find
    /// ([`delete_unanswered_copy`](Self::delete_unanswered_copy)).
    pub(crate) async fn discard_draft(
        &self,
        composition: &CompositionId,
    ) -> Option<UnansweredCopy> {
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .finished
            .insert(composition.clone());
        // Either an unknown composition or one never saved has nothing on the server, so
        // discarding it is already done.
        let Composition {
            account,
            message_id,
            key,
            queued,
            unanswered,
            ..
        } = self.forget(composition)?;
        if let Some(op) = queued {
            self.withdraw_queued_save(&account, op).await;
        }
        if let Some(key) = key {
            self.delete_stored_draft(&account, &key).await;
        }
        unanswered.then_some(UnansweredCopy {
            account,
            message_id,
        })
    }

    /// Forgets the composition, leaving the stored draft where it is.
    ///
    /// The host's `Close` for a composer that was dismissed without sending, and the send's own
    /// tail when the message could not go out ([`send_draft`](Self::send_draft)).
    pub(crate) fn close_composition(&self, composition: &CompositionId) {
        let _ = self.forget(composition);
    }

    /// Saves through `account`'s first provider, asking for `metadata` on the stored copy. `None`
    /// when it has none to save through; the inner result is the engine's.
    async fn put_draft(
        &self,
        account: &AccountId,
        draft: &Draft,
        replacing: Option<&ProviderKey>,
        metadata: &MessageMetadata,
    ) -> Option<Result<PutDraftOutcome, engine_api::ApiError>> {
        let acct = self.account_handle(account).await?;
        let provider = acct.providers.first()?;
        Some(
            self.engine
                .put_draft(provider, account, draft, replacing, metadata)
                .await,
        )
    }

    /// The account a composition opened on or was first saved under, which its saves go to.
    pub(crate) fn composition_account(&self, composition: &CompositionId) -> Option<AccountId> {
        self.joined(Some(composition), |open| open.account.clone())
    }

    /// The header every save of this composition carries, starting one if this is its first
    /// save.
    fn composition_message_id(
        &self,
        composition: &CompositionId,
        account: &AccountId,
    ) -> Option<MessageIdHeader> {
        let mut state = self.drafts.lock().expect("drafts mutex poisoned");
        if let Some(open) = state.open.get(composition) {
            return Some(open.message_id.clone());
        }
        let message_id = new_message_id()?;
        state.open.insert(
            composition.clone(),
            Composition::new(account.clone(), message_id.clone()),
        );
        Some(message_id)
    }

    /// What the server stores this composition under now.
    fn composition_key(&self, composition: &CompositionId) -> Option<ProviderKey> {
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .open
            .get(composition)
            .and_then(|open| open.key.clone())
    }

    /// Whether the last save put exactly this content on the server.
    ///
    /// A composition with a save still queued never matches, whatever the digest says: the
    /// queued op carries later words, so the content on the server is about to change under
    /// this one. Answering "saved" there would leave the user told their edit is stored
    /// while the drain is on its way to overwrite it with the version they undid.
    fn already_saved(&self, composition: &CompositionId, digest: u64) -> bool {
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .open
            .get(composition)
            .is_some_and(|open| open.queued.is_none() && open.saved == Some(digest))
    }

    /// Whether the last save held exactly this content and was never confirmed.
    fn is_held(&self, composition: &CompositionId, digest: u64) -> bool {
        self.draft_status(composition) == DraftStatus::Unconfirmed
            && self
                .joined(Some(composition), |open| {
                    open.queued.and(open.queued_digest)
                })
                .flatten()
                == Some(digest)
    }

    /// Records what the save stored, and under which key.
    fn record_save(&self, composition: &CompositionId, key: ProviderKey, digest: u64) {
        self.change_composition(composition, |open| {
            open.key = Some(key);
            open.saved = Some(digest);
            open.queued = None;
        });
    }

    /// Changes what is known of `composition`, if its composer is still open.
    fn change_composition(
        &self,
        composition: &CompositionId,
        change: impl FnOnce(&mut Composition),
    ) {
        let mut state = self.drafts.lock().expect("drafts mutex poisoned");
        if let Some(open) = state.open.get_mut(composition) {
            change(open);
        }
    }

    /// Whether `composition` was discarded or sent, so that nothing may store it again.
    fn is_finished(&self, composition: &CompositionId) -> bool {
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .finished
            .contains(composition)
    }

    /// Drops the composition and its hint, answering with what was known about it.
    ///
    /// The hint goes with it: a host that reuses a composition id must not open a fresh
    /// composer already saying the last one had saved. So does a draft of its reply still being
    /// made.
    fn forget(&self, composition: &CompositionId) -> Option<Composition> {
        let forgotten = {
            let mut state = self.drafts.lock().expect("drafts mutex poisoned");
            state.status.remove(composition);
            state.open.remove(composition)
        };
        self.cancel_ai_work(&AiWorkKey::Drafting(composition.clone()));
        forgotten
    }

    /// Reports a save that never reached a provider call.
    fn fail_draft(&self, composition: &CompositionId, reason: &str) {
        log::warn!("drafts: {reason}");
        self.set_draft_status(composition, DraftStatus::Failed);
    }

    /// Publishes the draft-save hint.
    ///
    /// Unlike the send hint this does **not** auto-clear. A composer stays open across many
    /// saves, and "saved" is the standing truth about the draft in it until the next save
    /// changes it; blanking it after a couple of seconds would leave the composer saying
    /// nothing about a draft that is safely on the server.
    fn set_draft_status(&self, composition: &CompositionId, status: DraftStatus) {
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .status
            .insert(composition.clone(), status);
        self.observer.surface_changed(Surface::DraftStatus);
    }
}

/// Renders the composer's content into the draft to store.
///
/// The same builder a send uses, so the quoted original and the signature pass the same
/// sanitisation gate on the way to the server (`docs/composer-security.md`). Unlike a send,
/// an empty recipient list is fine: a draft is unfinished by definition.
#[allow(clippy::too_many_arguments)]
fn build(
    message_id: MessageIdHeader,
    identity: &EmailAddress,
    to: &str,
    cc: &str,
    bcc: &str,
    subject: String,
    document: ComposerDocument,
    blobs: Vec<ComposerBlob>,
    pictures: &[engine_api::InlinePart],
) -> Option<Draft> {
    rich_draft(
        message_id,
        identity,
        parse_addresses(to),
        parse_addresses(cc),
        parse_addresses(bcc),
        subject,
        document,
        blobs,
        pictures,
    )
}
