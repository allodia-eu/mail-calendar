//! The reading surface's conversions: the open message's body and its attachment rows.
//!
//! A third sibling of `convert`, beside `convert_mailbox` and `convert_settings`, for the reason
//! those two exist: each file stays under the 500-line limit. No FFI macros live here, so the
//! generated bindings are unaffected by the split.

use mailcal_viewmodel::{
    AttachmentRow as AppAttachmentRow, DefaultReply, MailPerson as AppPerson, ReadingOrigin,
    ReadingSnapshot as AppReading,
};

use crate::{AttachmentRow, MailPerson, ReadingSnapshot};

impl From<AppReading> for ReadingSnapshot {
    fn from(snapshot: AppReading) -> Self {
        Self {
            key: snapshot.key,
            subject: snapshot.subject,
            from: snapshot.from,
            avatar: snapshot.avatar.into(),
            to: snapshot.to,
            cc: snapshot.cc,
            bcc: snapshot.bcc,
            html: snapshot.html,
            plain: snapshot.plain,
            has_remote_images: snapshot.has_remote_images,
            load_error: snapshot.load_error,
            attachments: snapshot
                .attachments
                .into_iter()
                .map(AttachmentRow::from)
                .collect(),
            labels: snapshot.labels.into_iter().map(Into::into).collect(),
            invitation: snapshot.invitation.map(Into::into),
            importance_banner: snapshot.importance_banner.map(Into::into),
            pending: snapshot.pending,
            from_name: snapshot.sender.name,
            from_address: snapshot.sender.address,
            sent_by_name: snapshot.sent_by.as_ref().map_or_default(|p| p.name.clone()),
            sent_by_address: snapshot.sent_by.map_or_default(|p| p.address),
            to_people: people(snapshot.to_people),
            cc_people: people(snapshot.cc_people),
            bcc_people: people(snapshot.bcc_people),
            default_reply_all: snapshot.default_reply == DefaultReply::ReplyAll,
            from_file: snapshot.origin == ReadingOrigin::File,
            date: snapshot.date,
        }
    }
}

fn people(list: Vec<AppPerson>) -> Vec<MailPerson> {
    list.into_iter()
        .map(|person| MailPerson {
            name: person.name,
            address: person.address,
        })
        .collect()
}

impl From<AppAttachmentRow> for AttachmentRow {
    fn from(row: AppAttachmentRow) -> Self {
        Self {
            id: row.id,
            file_name: row.file_name,
            media_type: row.media_type,
            size: row.size,
            opens_as_message: row.opens_as_message,
        }
    }
}
