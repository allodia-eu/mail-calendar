//! Moving a message out of the Outbox and back into Drafts, which is what Edit on a queued send
//! does.
//!
//! Once the user presses Send the message lives in one place, the Outbox, and nowhere else
//! (`docs/sending.md`). Edit is the user moving it back: it becomes a draft again, opened in a
//! composer that saves over that draft, holding every file it had. The order is what keeps it
//! from being lost on the way: the files are staged and the draft is saved, durably, before the
//! send leaves the queue. An app that ends between the two leaves the message in both places,
//! never in neither.

use std::path::Path;

use engine_api::{AccountId, Draft, DraftAttachmentDisposition, InlinePart, PendingOpId, Provider};
use mailcal_account::drafted_reply_keyword;
use mailcal_rules::compose::{kind_of, threading_of};

use super::reopen::Opening;
use crate::{
    App, ComposeOpening, CompositionId, helpers::new_message_id, protocol::StagedAttachment,
};

/// Rising counter for the staged files' names, as for a forward's.
static STAGE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Why a queued send could not be moved back into Drafts. It stays in the Outbox either way.
#[derive(Debug)]
pub(crate) enum NotMoved {
    /// It carries what a composer cannot hold (an invitation's answer), so editing it would
    /// send something else.
    NotEditable,
    /// Its files could not be written where the composer reads them.
    Staging(String),
    /// The draft could not be saved, nor queued to be.
    Save(String),
}

impl NotMoved {
    /// Why, in the words a log line uses.
    pub(crate) fn words(&self) -> String {
        match self {
            Self::NotEditable => {
                "it answers an invitation, which a composer cannot hold".to_owned()
            }
            Self::Staging(err) => {
                format!("its files could not be prepared for the composer: {err}")
            }
            Self::Save(err) => format!("it could not be saved as a draft: {err}"),
        }
    }
}

impl<P: Provider> App<P> {
    /// Saves `draft` as a draft of a new composition, staging its files into `staging`, and
    /// answers with what a host opens its composer from.
    ///
    /// The caller withdraws the send only after this succeeded, and calls
    /// [`discard_draft`](Self::discard_draft) on the composition it names if the withdrawal is
    /// refused, so the message is never in neither place.
    pub(crate) async fn move_to_drafts(
        &self,
        account: &AccountId,
        op: PendingOpId,
        draft: &Draft,
        staging: &str,
    ) -> Result<ComposeOpening, NotMoved> {
        if draft.calendar.is_some() {
            return Err(NotMoved::NotEditable);
        }
        let attachments = stage_draft_files(draft, staging).map_err(NotMoved::Staging)?;
        let Some(composition) = CompositionId::new(format!("outbox-{}-{}", op.get(), mint()))
        else {
            return Err(NotMoved::Save("could not name the composition".to_owned()));
        };
        // Its own `Message-ID`: the outbox makes the writes of one in order, so a save under the
        // send's would wait behind the send and could not be made before it is withdrawn.
        let drafted = draft
            .sent_copy_metadata
            .keywords
            .contains(&drafted_reply_keyword())
            || self.is_drafted_reply(&draft.message_id);
        let Some(message_id) = new_message_id() else {
            return Err(NotMoved::Save("could not name the draft".to_owned()));
        };
        let draft = &Draft {
            message_id,
            ..draft.clone()
        };
        let threading = threading_of(draft.in_reply_to.as_ref(), &draft.references);
        let request = self.open_composition(
            &composition,
            Opening {
                account: account.clone(),
                message_id: draft.message_id.clone(),
                key: None,
                kind: kind_of(threading.as_ref(), &draft.subject),
                threading,
                pictures: pictures_of(draft),
                to: join(&draft.to),
                cc: join(&draft.cc),
                bcc: join(&draft.bcc),
                subject: draft.subject.clone(),
                html: draft.html_body.clone(),
                text: draft.text_body.clone(),
                // The message it quotes is found through the stored one's thread, and a queued
                // send is not stored. Its quote opens with the attribution it was sent with.
                quote: None,
                attachments,
                attachments_failed: false,
                // It carries the signature it was written with.
                seeds_signature: false,
                importance: draft.importance,
                answering: None,
                drafted,
            },
        );
        let metadata = self.draft_metadata(&composition);
        match self.put_draft(account, draft, None, &metadata).await {
            // No digest: the composer's first save renders its own document, which is not
            // byte for byte this one, so it must write.
            Some(Ok(saved)) => {
                let kept = Some(&saved.kept);
                self.drafted_save_settled(account, &draft.message_id, &metadata, kept);
                self.adopt_saved_key(&composition, saved.key);
            }
            Some(Err(err)) => {
                // A save that waits, or that nobody knows was made, is still in the outbox with the
                // message's words, so the send can leave the queue.
                let kept = self
                    .record_unsaved(&composition, account, draft, None, &err)
                    .await;
                if !kept {
                    self.close_composition(&composition);
                    return Err(NotMoved::Save(err.to_string()));
                }
                self.drafted_save_settled(account, &draft.message_id, &metadata, None);
            }
            None => {
                self.close_composition(&composition);
                return Err(NotMoved::Save(
                    "the account has no provider to save through".to_owned(),
                ));
            }
        }
        Ok(request)
    }

    /// Records the key a save stored the composition under, with no digest.
    fn adopt_saved_key(&self, composition: &CompositionId, key: engine_api::ProviderKey) {
        self.change_composition(composition, |open| open.key = Some(key));
    }
}

/// The pictures `draft`'s HTML addresses by `cid:`, which the composer shows in the body rather
/// than staging as files.
fn pictures_of(draft: &Draft) -> Vec<InlinePart> {
    draft
        .attachments
        .iter()
        .filter_map(|file| match &file.disposition {
            DraftAttachmentDisposition::Inline { content_id } => Some(InlinePart::new(
                content_id.as_str(),
                file.media_type.clone(),
                file.content.clone(),
            )),
            DraftAttachmentDisposition::Attachment => None,
        })
        .collect()
}

/// Writes the files the composer attaches into `directory`, all or nothing. A picture shown in
/// the body is not one of them ([`pictures_of`]).
fn stage_draft_files(draft: &Draft, directory: &str) -> Result<Vec<StagedAttachment>, String> {
    let files: Vec<_> = draft
        .attachments
        .iter()
        .filter(|file| matches!(file.disposition, DraftAttachmentDisposition::Attachment))
        .collect();
    if files.is_empty() {
        return Ok(Vec::new());
    }
    std::fs::create_dir_all(directory).map_err(|err| err.to_string())?;
    let mut staged = Vec::with_capacity(files.len());
    for file in files {
        let seq = STAGE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = Path::new(directory).join(format!("{seq}-{}", safe_name(&file.file_name)));
        std::fs::write(&path, &file.content).map_err(|err| err.to_string())?;
        staged.push(StagedAttachment {
            path: path.to_string_lossy().into_owned(),
            file_name: file.file_name.clone(),
            media_type: file.media_type.clone(),
        });
    }
    log::info!(
        "composer: staged {} file(s) from a queued send",
        staged.len()
    );
    Ok(staged)
}

/// The file's name with anything that could leave the directory taken out. It comes from a
/// composer on this device, but the payload is stored, and a stored name is not trusted.
fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | '\0') {
                '_'
            } else {
                c
            }
        })
        .collect();
    match cleaned.trim_matches('.') {
        "" => "attachment".to_owned(),
        _ => cleaned,
    }
}

/// A value no two compositions this process mints share.
fn mint() -> u64 {
    STAGE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

fn join(addresses: &[engine_api::EmailAddress]) -> String {
    addresses
        .iter()
        .map(|address| address.email.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::safe_name;

    #[test]
    fn a_stored_file_name_cannot_leave_the_staging_directory() {
        assert_eq!(safe_name("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(safe_name("a\\b.pdf"), "a_b.pdf");
        assert_eq!(safe_name(".."), "attachment");
        assert_eq!(safe_name("report.pdf"), "report.pdf");
    }
}
