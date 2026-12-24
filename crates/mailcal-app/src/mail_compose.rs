//! Rich-compose mail operations: the send every composer makes, plus the reply-recipient
//! suggestion a reply opens with. A second `impl App` block (like `reading`/`calendar_ops`) so
//! `mail_ops.rs` stays under the 500-line limit; it reuses the send and account helpers that live
//! in `mail_ops.rs` (`send_draft`, `account_identity`, `fail_send`, `find_message_in`) and
//! `compose_account` in `send_settings.rs`.

use std::collections::HashMap;

use engine_api::{
    AccountId, ContentIdHeader, Draft, DraftAttachment, EmailAddress, InlinePart, Message,
    MessageIdHeader, Provider,
};
use mailcal_composer::{
    ComposerDocument, DraftBlobHandle, OutputAttachment, render as render_composer,
};
use mailcal_rules::{
    DefaultReply, RecipientSuggestion, default_reply, parse_addresses, reply_recipients,
};

use crate::{
    App, CompositionId,
    helpers::new_message_id,
    mail_compose_quote::{reattach_quote_cids, sanitize_quote_bodies},
    protocol::ComposerBlob,
    reference::MessageRef,
};

impl<P: Provider> App<P> {
    /// Renders a shared composer document, resolves host blob bytes, and submits the
    /// resulting rich draft through the durable outbox. `from` is the account the user picked in
    /// the composer's From dropdown; `None` sends from the account `composition` opened on, and
    /// derives one for a composition the core was never told of ([`App::compose_account`]: the
    /// selected account, else the default send account, else the first, each used for mail). The
    /// `to`/`cc`/`bcc` fields are the host's comma-separated recipient lists (see
    /// [`parse_addresses`]); Bcc recipients are delivered but hidden by the engine.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn submit_rich_mail(
        &self,
        from: Option<AccountId>,
        to: String,
        cc: String,
        bcc: String,
        subject: String,
        document: ComposerDocument,
        blobs: Vec<ComposerBlob>,
        composition: Option<CompositionId>,
    ) {
        // Without a From, a composition goes out from the account it opened on, the one its
        // saves go to: a reply from the account that received the original.
        let opened_on = composition
            .as_ref()
            .and_then(|composition| self.composition_account(composition));
        let account = match from.or(opened_on) {
            Some(account) => account,
            // No accounts configured at all, nothing to send from, and nothing to report.
            None => match self.compose_account() {
                Some(account) => account,
                None => return,
            },
        };
        let Some(identity) = self.identity_or_fail(&account).await else {
            return;
        };
        let to = parse_addresses(&to);
        let cc = parse_addresses(&cc);
        let bcc = parse_addresses(&bcc);
        if to.is_empty() && cc.is_empty() && bcc.is_empty() {
            // No resolvable recipient; never send a recipient-less draft. The command surface
            // enforces this for every caller (the future MCP/AI adapters too), not just the
            // clients' Send-button gating.
            self.fail_send().await;
            return;
        }
        // A composition reopened on a message keeps the parts its quoted original's pictures
        // came from; any other new message has no quoted original to re-attach.
        let pictures = self.composition_pictures(composition.as_ref());
        let Some(draft) = new_message_id().and_then(|message_id| {
            rich_draft(
                message_id, &identity, to, cc, bcc, subject, document, blobs, &pictures,
            )
        }) else {
            self.fail_send().await;
            return;
        };
        // A reply moved back out of the Outbox stays a reply, and keeps its importance.
        let draft = self.with_composition(composition.as_ref(), draft);
        let draft = self.mark_drafted_reply(composition.as_ref(), &account, draft);
        self.send_draft(&account, &draft, composition.as_ref())
            .await;
    }

    /// Computes the suggested recipients for a reply (or reply-all) to `message`, for a
    /// host to pre-fill the composer's editable `To`/`Cc` fields before the user sends.
    ///
    /// Decided by [`reply_recipients`] for the account's own identity. Both fields are empty when
    /// the original isn't in the account's synced set.
    pub async fn reply_recipients(
        &self,
        message: MessageRef,
        reply_all: bool,
    ) -> RecipientSuggestion {
        let Some(original) = self.find_message_in(&message).await else {
            return RecipientSuggestion::default();
        };
        self.reply_recipients_of(&message, &original, reply_all)
            .await
    }

    /// [`reply_recipients`](Self::reply_recipients) for a caller that has already resolved the
    /// original, so it is not looked up again.
    pub(crate) async fn reply_recipients_of(
        &self,
        message: &MessageRef,
        original: &Message,
        reply_all: bool,
    ) -> RecipientSuggestion {
        let own = self.account_identity(&message.account).await;
        reply_recipients(&original.envelope, own.as_ref(), reply_all)
    }

    /// Which of the two `original` defaults to ([`default_reply`]).
    pub(crate) async fn default_reply(
        &self,
        message: &MessageRef,
        original: &Message,
    ) -> DefaultReply {
        let own = self.account_identity(&message.account).await;
        default_reply(&original.envelope, own.as_ref())
    }

    /// Fetches the inline (`cid:`) parts of the message a reply/forward quotes, so the
    /// quoted body's resolved `data:` images can be re-attached as `cid:` parts on send
    /// (see [`reattach_quote_cids`]). Reuses the raw blob the reading-view body fetch
    /// already cached ([`engine_api::Engine::message_inline_parts`]). Best-effort: no
    /// account/provider or a fetch error yields an empty list, so the quote simply keeps
    /// its `data:` images rather than failing the send.
    pub(crate) async fn original_inline_parts(
        &self,
        message: &MessageRef,
        original: &Message,
    ) -> Vec<InlinePart> {
        let Some(acct) = self.account_handle(&message.account).await else {
            return Vec::new();
        };
        let Some(provider) = acct.providers.first() else {
            return Vec::new();
        };
        self.engine
            .message_inline_parts(provider, &message.account, original)
            .await
            .unwrap_or_default()
    }
}

/// Renders a composer document into a rich (HTML + plain-text + attachments) draft from
/// `identity` to the `to`/`cc`/`bcc` recipients, resolving inline/regular attachment bytes
/// from the host `blobs`. The base builder shared by new-message, reply, forward and a saved
/// draft; reply layers its `In-Reply-To`/`References` threading onto the returned draft.
///
/// `message_id` is a parameter rather than minted here because a draft is built repeatedly:
/// every save of one composition is the same message and carries the same header, which is
/// what lets a queued save supersede the one before it (`crate::draft_ops`). A send mints a
/// fresh one per call.
#[allow(clippy::too_many_arguments)]
pub(crate) fn rich_draft(
    message_id: MessageIdHeader,
    identity: &EmailAddress,
    to: Vec<EmailAddress>,
    cc: Vec<EmailAddress>,
    bcc: Vec<EmailAddress>,
    subject: String,
    mut document: ComposerDocument,
    blobs: Vec<ComposerBlob>,
    inline_parts: &[InlinePart],
) -> Option<Draft> {
    // A quoted original is HTML the editor round-tripped back to us; untrusted. Re-sanitise
    // every quote body to the inert subset before it is rendered into the outgoing message, so
    // an edited (or injected) quote can never carry script/handlers into a sent draft. This is
    // the composer-security gate for quoted content; it runs in the shared core, so it holds on
    // every platform regardless of what a client's editor emits (see `docs/composer-security.md`).
    sanitize_quote_bodies(&mut document);
    // The signature block is the other body the composer emits verbatim, and it comes back
    // through the same untrusted editor: so it passes the same gate (`mail_compose_signature`).
    crate::mail_compose_signature::sanitize_signature_bodies(&mut document);
    // After re-sanitising, turn each quoted-original inline `data:` image back into a `cid:`
    // reference to its original part; what Outlook/Thunderbird produce, and what an Outlook
    // reader renders; collecting those parts to attach below. A quote with no such image, or a
    // non-reply (empty `inline_parts`), yields nothing.
    let quoted_inline = reattach_quote_cids(&mut document, inline_parts);
    // The signature's images take the same route to `cid:`, but from the opposite starting point:
    // they were never MIME parts, so their ids are minted rather than preserved.
    let signature_inline = crate::mail_compose_signature::reattach_signature_cids(&mut document);
    let output = render_composer(&document).ok()?;
    // A picture the editor captured itself (a paste, or the "show it in the message" answer on a
    // drop) has no host blob to resolve: its bytes ride in the document as a `data:` URI, keyed by
    // the same attachment id the manifest names.
    let data_urls: HashMap<&mailcal_composer::AttachmentId, &str> = document
        .attachments
        .iter()
        .filter_map(|attachment| {
            attachment
                .data_url
                .as_deref()
                .map(|url| (&attachment.id, url))
        })
        .collect();
    let mut blob_map = blob_map(blobs);
    let mut draft = Draft::new(message_id, identity.clone(), to, subject, output.plain_text)
        .with_html_body(output.html)
        .with_cc(cc)
        .with_bcc(bcc);

    for attachment in output.inline_attachments {
        draft = draft.with_attachment(engine_attachment(
            attachment,
            &mut blob_map,
            &data_urls,
            true,
        )?);
    }
    for attachment in output.attachments {
        draft = draft.with_attachment(engine_attachment(
            attachment,
            &mut blob_map,
            &data_urls,
            false,
        )?);
    }
    // The re-attached quoted-original inline images carry their own bytes and Content-ID (there
    // is no host blob to resolve), so they are added straight to the draft. The signature's
    // rewritten images arrive the same way, with the ids minted for them.
    for attachment in quoted_inline.into_iter().chain(signature_inline) {
        draft = draft.with_attachment(attachment);
    }
    Some(draft)
}

fn blob_map(blobs: Vec<ComposerBlob>) -> HashMap<DraftBlobHandle, Vec<u8>> {
    blobs
        .into_iter()
        .map(|blob| (blob.handle, blob.bytes))
        .collect()
}

/// Resolves one manifest entry into an engine attachment, taking its bytes from the host blob it
/// names or, for a picture the document carried itself, by decoding its `data:` URI.
///
/// The decode is the narrow one the signature rewrite uses: base64 `image/*` only, so a document
/// can never turn arbitrary bytes into a part. An entry that names neither a resolvable blob nor a
/// decodable image fails the send rather than putting an empty part on the wire.
fn engine_attachment(
    attachment: OutputAttachment,
    blobs: &mut HashMap<DraftBlobHandle, Vec<u8>>,
    data_urls: &HashMap<&mailcal_composer::AttachmentId, &str>,
    inline: bool,
) -> Option<DraftAttachment> {
    let OutputAttachment {
        id,
        blob,
        file_name,
        media_type,
        size,
        cid,
    } = attachment;
    // The decoded URI's own media type wins over the manifest's: it describes the bytes actually
    // being attached, and it is the one the narrow image check passed.
    let (media_type, bytes) = match blob {
        Some(blob) => (media_type, blobs.remove(&blob)?),
        None => mailcal_rules::decode_data_image(data_urls.get(&id).copied()?)?,
    };
    if let Some(expected) = size
        && expected != bytes.len() as u64
    {
        return None;
    }
    if inline {
        let cid = ContentIdHeader::new(cid?.as_str()).ok()?;
        Some(DraftAttachment::inline(file_name, media_type, cid, bytes))
    } else {
        Some(DraftAttachment::attachment(file_name, media_type, bytes))
    }
}
