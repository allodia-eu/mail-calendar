//! Pure rendering keys for mailbox rows.

#[cfg(test)]
use mailcal_bindings::SnapshotRow;
use mailcal_bindings::{FlatRow, LabelLook, MessageImportance, ThreadMessage, ThreadRow};

use super::{avatar::AvatarData, mailbox::ThreadKey, timestamps::MailClock};
use crate::l10n;

/// Everything a message row draws and the clock its timestamp uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DisplayRow {
    pub(super) key: String,
    /// The conversation this row stands for, or `None` for a single message.
    pub(super) thread: Option<ThreadKey>,
    pub(super) avatar: AvatarData,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) date: String,
    pub(super) unread: bool,
    pub(super) flagged: bool,
    pub(super) has_attachment: bool,
    pub(super) importance: MessageImportance,
    /// The labels the row has room for, and how many more it carries.
    pub(super) labels: Vec<LabelLook>,
    pub(super) more_labels: u32,
    pub(super) count: u32,
    pub(super) clock: MailClock,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact the row draws; `outgoing` and `draft` never both hold"
)]
pub(super) struct DisplayMessage {
    pub(super) key: String,
    pub(super) avatar: AvatarData,
    pub(super) from: String,
    pub(super) preview: String,
    pub(super) date: String,
    pub(super) unread: bool,
    pub(super) flagged: bool,
    pub(super) outgoing: bool,
    pub(super) draft: bool,
    pub(super) has_attachment: bool,
    pub(super) importance: MessageImportance,
    pub(super) labels: Vec<LabelLook>,
    pub(super) more_labels: u32,
}

#[cfg(test)]
pub(super) fn display_row(snapshot: &SnapshotRow, clock: &MailClock) -> DisplayRow {
    match snapshot {
        SnapshotRow::Flat { row } => flat_display(row, clock),
        SnapshotRow::Thread { row } => thread_display(row, clock),
    }
}

pub(super) fn flat_display(row: &FlatRow, clock: &MailClock) -> DisplayRow {
    DisplayRow {
        key: format!("m/{}/{}", row.account, row.key),
        thread: None,
        avatar: AvatarData::from(&row.avatar),
        title: subject_or_fallback(&row.subject),
        subtitle: one_line(&row.from),
        date: row.date.clone(),
        unread: row.unread,
        flagged: row.flagged,
        has_attachment: row.has_attachment,
        importance: row.importance,
        labels: row.labels.clone(),
        more_labels: row.more_labels,
        count: 1,
        clock: clock.clone(),
    }
}

pub(super) fn thread_display(row: &ThreadRow, clock: &MailClock) -> DisplayRow {
    DisplayRow {
        key: format!("t/{}/{}", row.account, row.thread_id),
        thread: Some(ThreadKey::of(row)),
        avatar: AvatarData::from(&row.avatar),
        title: subject_or_fallback(&row.subject),
        subtitle: one_line(&row.latest_from),
        date: row.latest_date.clone(),
        unread: row.unread_count > 0,
        flagged: row.flagged,
        has_attachment: row.has_attachment,
        importance: row.importance,
        labels: row.labels.clone(),
        more_labels: row.more_labels,
        count: row.message_count,
        clock: clock.clone(),
    }
}

pub(super) fn message_display(message: &ThreadMessage) -> DisplayMessage {
    DisplayMessage {
        key: message.key.clone(),
        avatar: AvatarData::from(&message.avatar),
        from: one_line(&message.from),
        preview: one_line(&message.preview),
        date: message.date.clone(),
        unread: message.unread,
        flagged: message.flagged,
        outgoing: message.outgoing,
        draft: message.draft,
        has_attachment: message.has_attachment,
        importance: message.importance,
        labels: message.labels.clone(),
        more_labels: message.more_labels,
    }
}

fn subject_or_fallback(subject: &str) -> String {
    if subject.trim().is_empty() {
        l10n::mail_no_subject().to_owned()
    } else {
        one_line(subject)
    }
}

/// One line of whatever the message gave us: a subject or a snippet carries the body's own
/// breaks, and every surface that quotes a message flattens them the same way.
pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
