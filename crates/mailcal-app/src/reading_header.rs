//! The part of a reading snapshot that needs no account: the header drawn from a message's
//! envelope, the sanitised HTML, and the attachment rows. A message in a mailbox
//! (`crate::reading`) and a message from a file (`crate::message_file`) are projected through
//! these, so the two draw alike.

use engine_api::{EmailAddress, Envelope, MessageAttachment, Provider};
use mailcal_rules::{
    Avatar,
    avatar::{self},
};
use mailcal_viewmodel::{AttachmentRow, MailPerson, ReadingSnapshot, importance_banner};

use crate::App;

impl<P: Provider> App<P> {
    /// The snapshot's header fields for a message with `envelope`; every other field default.
    pub(crate) fn reading_header(&self, envelope: &Envelope) -> ReadingSnapshot {
        ReadingSnapshot {
            subject: envelope.subject.clone().unwrap_or_default(),
            // The sender line, shown in the reading header as the full `Name <email>` (the list
            // row shows just the name). `from` is a list, but a message has one author, take the
            // first, matching the sender the list row summarises.
            from: envelope
                .from
                .first()
                .map_or_else(String::new, format_address),
            // The header draws the avatar beside the sender, so it names the same person the
            // list row did, and must therefore draw the *same* face. Built without the photo
            // and it replaces the row's when the snapshot lands: the list shows a photograph
            // and opening the message shows a monogram.
            avatar: self.sender_avatar(envelope.from.first()),
            // The recipient headers, for the reading view. `bcc` is only ever populated on the
            // sender's own Sent/Drafts copy (whose stored message carries a Bcc header), so
            // the sender sees whom they Bcc'd, while a received message shows none.
            to: format_addresses(&envelope.to),
            cc: format_addresses(&envelope.cc),
            bcc: format_addresses(&envelope.bcc),
            sender: envelope.from.first().map_or_default(person),
            to_people: envelope.to.iter().map(person).collect(),
            cc_people: envelope.cc.iter().map(person).collect(),
            sent_by: sent_by(envelope),
            bcc_people: envelope.bcc.iter().map(person).collect(),
            importance_banner: importance_banner(envelope.importance),
            ..ReadingSnapshot::default()
        }
    }

    /// The reading header's avatar, for the same sender the header names.
    ///
    /// The photo comes from the map the list already filled, so opening a message shows the
    /// face the row showed rather than falling back to the monogram.
    pub(crate) fn sender_avatar(&self, address: Option<&EmailAddress>) -> Avatar {
        address.map_or_else(Avatar::default, |address| {
            avatar::resolve(
                address.name.as_deref().unwrap_or_default(),
                &address.email,
                self.resolved_photo(&address.email),
            )
        })
    }
}

/// The engine's raw (unsanitised) HTML made safe to leave the core (`engine_html::sanitize`):
/// the HTML, whether it references a remote resource the host gates, and whether it references
/// an inline `cid:` image the caller resolves to a `data:` URI. Inline images are part of the
/// message, not remote content, so resolving them is not gated.
pub(crate) fn sanitized_html(raw: &str) -> (String, bool, bool) {
    let sanitized = engine_html::sanitize(raw);
    let has_remote_images = sanitized.has_remote_images();
    let has_cid_references = sanitized.has_cid_references();
    (sanitized.into_html(), has_remote_images, has_cid_references)
}

pub(crate) fn attachment_row(attachment: &MessageAttachment) -> AttachmentRow {
    AttachmentRow {
        id: attachment.id().as_u32(),
        file_name: attachment.file_name().to_owned(),
        media_type: attachment.media_type().to_owned(),
        size: attachment.size(),
        opens_as_message: crate::message_file::opens_as_message(
            attachment.media_type(),
            attachment.file_name(),
        ),
    }
}

/// Formats an address list for display: each as `Name <email>` (when a display name is
/// present) or bare `email`, comma-joined. Empty for an empty list.
pub(crate) fn format_addresses(addresses: &[EmailAddress]) -> String {
    addresses
        .iter()
        .map(format_address)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The `Sender` of a message as a person, when it names none of the `From` addresses (case
/// aside). IMAP and Graph fill the sender from `From` when no header says otherwise, so equal
/// addresses mean nobody sent on anyone's behalf.
fn sent_by(envelope: &Envelope) -> Option<MailPerson> {
    let sender = envelope.sender.first()?;
    let sender_email = sender.email.trim();
    let authors = &envelope.from;
    let is_an_author = authors
        .iter()
        .any(|from| from.email.trim().eq_ignore_ascii_case(sender_email));
    (!sender_email.is_empty() && !authors.is_empty() && !is_an_author).then(|| person(sender))
}

/// One address as a person: the display name trimmed, empty when blank, beside the address.
fn person(address: &EmailAddress) -> MailPerson {
    MailPerson {
        name: address.name.as_deref().map_or_default(str::trim).to_owned(),
        address: address.email.clone(),
    }
}

/// Formats one address as `Name <email>` when it has a non-blank display name, else `email`.
pub(crate) fn format_address(address: &EmailAddress) -> String {
    match &address.name {
        Some(name) if !name.trim().is_empty() => format!("{name} <{}>", address.email),
        _ => address.email.clone(),
    }
}
