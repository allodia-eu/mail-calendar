//! The FFI half of keeping a composed message on the server: the verbs a composer drives,
//! the hint it renders, and the interval its idle timer counts.
//!
//! Its own file rather than an addition to [`crate::composer`], which is at the 500-line
//! limit. The rules these expose are in `docs/drafts.md`.

use mailcal_app::{
    CompositionId, DraftStatus as AppDraftStatus, DraftsIntent, Intent as AppIntent,
};

use crate::{
    MailcalApp, MailcalError,
    composer::{ComposerBlob, Recipients, prepare_rich, send_account},
    composer_files::prepare_with_files,
};

/// The state of the most recent draft save (pulled after a `Surface::DraftStatus` signal).
///
/// **A hint, never a gate.** No state here should stop a composer being closed, and none is
/// worth a modal: saving a draft is not something the user asked about out loud.
// Copy, because the one client that consumes these bindings as Rust keeps a status per open
// composer and reads it out of a map. It changes nothing for the generated languages.
#[derive(uniffi::Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftStatus {
    /// Nothing has been saved this session.
    Idle,
    /// A save is in flight.
    Saving,
    /// The draft is on the server. Also the answer to a save whose content was unchanged,
    /// which writes nothing and is still honestly saved.
    Saved,
    /// The save has **not** reached the server yet and is waiting for a network. Show it as
    /// pending, never as a failure: the words are not lost, and the save goes out by itself.
    Queued,
    /// The server may have the draft, and did not say so. Show it as a warning, never as a
    /// failure: the words are held in the Outbox, and the next save takes their place.
    Unconfirmed,
    /// The save did not reach the server and nothing will retry it.
    Failed,
}

impl From<AppDraftStatus> for DraftStatus {
    fn from(status: AppDraftStatus) -> Self {
        match status {
            AppDraftStatus::Idle => Self::Idle,
            AppDraftStatus::Saving => Self::Saving,
            AppDraftStatus::Saved => Self::Saved,
            AppDraftStatus::Queued => Self::Queued,
            AppDraftStatus::Unconfirmed => Self::Unconfirmed,
            AppDraftStatus::Failed => Self::Failed,
        }
    }
}

/// How many seconds a composer sits untouched before it saves.
///
/// Read rather than hard-coded, so the four clients cannot disagree about it. A client
/// restarts its timer on every keystroke: the trigger is the pause, not the clock.
#[must_use]
#[uniffi::export]
pub fn draft_autosave_idle_seconds() -> u64 {
    mailcal_app::DRAFT_AUTOSAVE_IDLE.as_secs()
}

#[uniffi::export]
impl MailcalApp {
    /// Stores the composer's content in the account's Drafts folder, replacing what this
    /// composition's previous save left there.
    ///
    /// `composition` names the composer, and the host keeps one id per open composer for as
    /// long as it lives: that is what lets two composers save without superseding each
    /// other's draft. `document_json` and `blobs` carry the body exactly as
    /// [`MailcalApp::submit_composition`] does.
    ///
    /// Both the explicit "Save as draft" and the idle timer call this, and the core cannot
    /// tell them apart. Fire-and-forget: it returns once the document validates, and the
    /// observer fires on `Surface::DraftStatus` when the save settles. A save with no network
    /// is queued rather than lost, which the status reports as `Queued`.
    ///
    /// Unlike a send, empty recipients are fine: a draft is unfinished by definition.
    ///
    /// **A composer holding picked or resumed files calls
    /// [`MailcalApp::save_draft_with_files`] instead**, which reads their bytes; this one
    /// carries only what the editor itself holds.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Composer`] if `document_json` is invalid, validation fails, a
    /// blob handle is blank or a required blob is missing, and [`MailcalError::Engine`] if
    /// `composition` is blank or `from` is not an account id. A provider failure is reported
    /// through the status, not returned here.
    #[uniffi::method(default(from = None))]
    pub fn save_draft(
        &self,
        composition: String,
        recipients: Recipients,
        subject: String,
        document_json: String,
        blobs: Vec<ComposerBlob>,
        from: Option<String>,
    ) -> Result<(), MailcalError> {
        let composition = composition_id(composition)?;
        let (document, blobs) = prepare_rich(&document_json, blobs)?;
        let Recipients { to, cc, bcc } = recipients;
        self.spawn_dispatch(AppIntent::Drafts(DraftsIntent::Save {
            composition,
            from: send_account(from)?,
            to,
            cc,
            bcc,
            subject,
            document,
            blobs,
            then_close: false,
        }));
        Ok(())
    }

    /// [`MailcalApp::save_draft`] for a composer: the message with the files the composition
    /// holds (`composer_files`), the ones the user attached and the ones it opened with.
    ///
    /// The byte read happens here rather than in the host, exactly as on
    /// [`MailcalApp::submit_composition`], so file content does not cross the FFI.
    ///
    /// **A composer saves through this one, never the other.** A save replaces the copy on the
    /// server, so a save that left the files out would take them off it: the user's attachment
    /// would be gone from a draft they are still writing, with nothing said.
    ///
    /// # Errors
    ///
    /// As [`MailcalApp::save_draft`], plus [`MailcalError::Composer`] when a selected file
    /// cannot be read.
    #[uniffi::method(default(from = None))]
    pub fn save_draft_with_files(
        &self,
        composition: String,
        recipients: Recipients,
        subject: String,
        document_json: String,
        from: Option<String>,
    ) -> Result<(), MailcalError> {
        self.save_with_files(
            composition,
            recipients,
            subject,
            &document_json,
            from,
            false,
        )
    }

    /// Saves what a composer holds and then forgets the composition: what **leaving** a
    /// composer means, whether by a click on another message or folder, a closed window or a
    /// back gesture. The draft stays in Drafts and nobody is asked anything.
    ///
    /// One call rather than [`MailcalApp::save_draft_with_files`] then
    /// [`MailcalApp::close_composition`], because the two would be separate tasks and the
    /// close could land first, leaving the save nothing to supersede and the server two
    /// copies. A composer whose words are already saved writes nothing.
    ///
    /// **Only for a composer something was written in.** One left untouched, or a reply
    /// holding only its quoted original, calls `close_composition`: saving it would put an
    /// empty or quote-only message into Drafts.
    ///
    /// # Errors
    ///
    /// As [`MailcalApp::save_draft_with_files`].
    #[uniffi::method(default(from = None))]
    pub fn save_draft_and_close(
        &self,
        composition: String,
        recipients: Recipients,
        subject: String,
        document_json: String,
        from: Option<String>,
    ) -> Result<(), MailcalError> {
        self.save_with_files(composition, recipients, subject, &document_json, from, true)
    }

    /// Removes this composition's stored draft from the server and forgets the composition.
    ///
    /// A composition that was never saved reaches no server: there is nothing there to
    /// remove, and calling this on one is not an error.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Engine`] if `composition` is blank.
    pub fn discard_draft(&self, composition: String) -> Result<(), MailcalError> {
        let composition = composition_id(composition)?;
        self.composer_files.forget(&composition);
        self.spawn_dispatch(AppIntent::Drafts(DraftsIntent::Discard { composition }));
        Ok(())
    }

    /// Forgets the composition, leaving the stored draft where it is: the composer closed and
    /// the draft stays in Drafts.
    ///
    /// **A host calls this when a composer closes without sending.** Without it the core holds
    /// a record per composer for the life of the process, and a host that reuses a composition
    /// id would have its next draft supersede the previous one.
    ///
    /// **Never after a submit that was accepted.** The send owns the composition from then on
    /// and finishes with it when the message settles, taking the stored draft away or leaving
    /// it. A host that closed it as well would be racing that: the two are separate tasks, and
    /// this one landing first leaves the send with no record to find and the draft in the
    /// user's Drafts folder for ever.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Engine`] if `composition` is blank.
    pub fn close_composition(&self, composition: String) -> Result<(), MailcalError> {
        let composition = composition_id(composition)?;
        self.composer_files.forget(&composition);
        self.spawn_dispatch(AppIntent::Drafts(DraftsIntent::Close { composition }));
        Ok(())
    }

    /// How `composition`'s most recent save ended.
    ///
    /// A `Surface::DraftStatus` signal says that *some* composition's save moved, not which,
    /// so every open composer re-pulls its own. One that has saved nothing yet, and one that
    /// has closed, both read `Idle`: never another composer's state.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Engine`] if `composition` is blank.
    pub fn draft_status(&self, composition: String) -> Result<DraftStatus, MailcalError> {
        Ok(self.app.draft_status(&composition_id(composition)?).into())
    }

    /// Whether `composition` has a copy in Drafts, or a save queued for one: what Discard
    /// would remove. A composer asks before discarding only when this holds or something has
    /// been written, because otherwise there is nothing to lose.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Engine`] if `composition` is blank.
    pub fn draft_is_stored(&self, composition: String) -> Result<bool, MailcalError> {
        Ok(self.app.draft_is_stored(&composition_id(composition)?))
    }
}

impl MailcalApp {
    /// The two file-carrying saves, which differ only in whether the composer is being left.
    #[allow(clippy::too_many_arguments)]
    fn save_with_files(
        &self,
        composition: String,
        recipients: Recipients,
        subject: String,
        document_json: &str,
        from: Option<String>,
        then_close: bool,
    ) -> Result<(), MailcalError> {
        let composition = composition_id(composition)?;
        let files = self.composer_files.attachments(&composition);
        let prepared = prepare_with_files(document_json, files)?;
        let from = send_account(from)?;
        if then_close {
            self.composer_files.forget(&composition);
        }
        let Recipients { to, cc, bcc } = recipients;
        self.spawn_with_files(prepared, move |document, blobs| {
            AppIntent::Drafts(DraftsIntent::Save {
                composition,
                from,
                to,
                cc,
                bcc,
                subject,
                document,
                blobs,
                then_close,
            })
        });
        Ok(())
    }
}

/// Names the composition a message being **sent** was written in, when the host names one.
///
/// `None` (the default) means a send with no composer behind it, such as an assistant's. A
/// blank id is refused rather than dropped to `None`, on the same terms as a malformed
/// From-account ([`send_account`](crate::composer::send_account)): a send that quietly
/// forgot its composition leaves the draft in the user's Drafts folder after the message
/// has gone.
pub(crate) fn sent_composition(
    composition: Option<String>,
) -> Result<Option<CompositionId>, MailcalError> {
    composition.map(composition_id).transpose()
}

/// Names a composition, refusing a blank id.
///
/// Refused rather than defaulted: a blank id would merge every composer's draft into one
/// record, and each save would then supersede a different composer's stored copy.
pub(crate) fn composition_id(value: String) -> Result<CompositionId, MailcalError> {
    CompositionId::new(value)
        .ok_or_else(|| MailcalError::Engine("composition id is blank".to_owned()))
}
