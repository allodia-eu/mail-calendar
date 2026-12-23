//! How far the new-mail passes have seen each account's Inbox, and whether a pass announces what
//! it finds (`docs/background-sync.md`), kept in the shared preferences file.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

use engine_api::{MailListRow, MessageIdHeader, UtcDateTime};
use time::OffsetDateTime;

use crate::{fingerprint::Fingerprint, preferences_file::PreferencesFile};

/// How far the passes have seen one account's Inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotifyMark {
    /// The newest instant of an inbound message a pass saw, in whole seconds.
    pub(crate) at: UtcDateTime,
    /// The messages a pass saw with that instant, by `identity`: another one may still arrive
    /// in the same second. `None` where the file holds the instant alone; every message with it
    /// then counts as seen.
    seen: Option<BTreeSet<String>>,
}

impl NotifyMark {
    /// The mark of a pass that saw `rows`, all received at `at`.
    pub(crate) fn new<'a>(
        at: UtcDateTime,
        rows: impl IntoIterator<Item = &'a MailListRow>,
    ) -> Self {
        Self {
            at,
            seen: Some(rows.into_iter().map(identity).collect()),
        }
    }

    /// Whether a pass has already seen `row`, received at `received`.
    pub(crate) fn covers(&self, row: &MailListRow, received: UtcDateTime) -> bool {
        match received.cmp(&self.at) {
            Ordering::Less => true,
            Ordering::Equal => self
                .seen
                .as_ref()
                .is_none_or(|seen| seen.contains(&identity(row))),
            Ordering::Greater => false,
        }
    }

    /// The mark once a pass found `newest` in the Inbox. It never moves back, and keeps the
    /// messages of its second that have left the Inbox, which may return.
    pub(crate) fn advanced(self, newest: Self) -> Self {
        match newest.at.cmp(&self.at) {
            Ordering::Less => self,
            Ordering::Greater => newest,
            Ordering::Equal => Self {
                at: self.at,
                seen: Some(
                    [self.seen, newest.seen]
                        .into_iter()
                        .flatten()
                        .flatten()
                        .collect(),
                ),
            },
        }
    }
}

/// Names a message from one pass to the next: by its `Message-ID`, since an IMAP server gives a
/// message moved out of the Inbox and back another key, or by its key where it has none.
fn identity(row: &MailListRow) -> String {
    let mut print = Fingerprint::new();
    let message_id = row.mail.message_id.as_ref().map(MessageIdHeader::as_str);
    print.feed(message_id);
    if message_id.is_none() {
        print.feed(Some(row.mail.key.as_str()));
    }
    print.finish()
}

/// The current wall-clock instant as a [`UtcDateTime`] (whole seconds), matching the engine's
/// own `SystemClock`. Seeds a first background pass over an **empty** inbox, so the next arrival
/// notifies rather than being swallowed as the seed, and stamps the session start a desktop
/// scan floors its reports at.
pub(crate) fn now_utc() -> UtcDateTime {
    let now = OffsetDateTime::now_utc();
    UtcDateTime::new(
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
    )
    .expect("a civil UTC time from the system clock is always representable")
}

/// The persisted per-account marks, and whether a pass announces what it finds. Stored in the
/// shared `preferences.toml` (read-modify-write, preserving sibling settings) exactly like
/// [`SyncSettingsState`](crate::sync_settings); RFC3339 on disk, parsed to [`UtcDateTime`] here.
pub(crate) struct NotifyMarksState {
    marks: BTreeMap<String, NotifyMark>,
    pub(crate) announce: bool,
    prefs: PreferencesFile,
    /// When this state was built, which is when the core was: the floor a desktop cached scan
    /// reports above. It lives beside the marks because it is the same bookkeeping, one instant
    /// per session rather than one per account.
    pub(crate) session_start: UtcDateTime,
}

impl NotifyMarksState {
    /// Loads the stored marks from the preferences file (dropping any that fail to parse; a
    /// corrupt entry simply re-seeds that account on the next pass).
    pub(crate) fn new(prefs: PreferencesFile) -> Self {
        let stored = prefs.load();
        let announce = stored.new_mail_notifications;
        let mut seen = stored.notify_seen;
        let marks = stored
            .notify_marks
            .into_iter()
            .filter_map(|(id, raw)| {
                let at = raw.parse().ok()?;
                let seen = seen.remove(&id).map(BTreeSet::from_iter);
                Some((id, NotifyMark { at, seen }))
            })
            .collect();
        Self {
            marks,
            announce,
            prefs,
            session_start: now_utc(),
        }
    }

    /// Sets whether a pass announces new mail, and writes it behind.
    pub(crate) fn set_announce(&mut self, on: bool) {
        self.announce = on;
        self.prefs
            .edit(move |prefs| prefs.new_mail_notifications = on);
    }

    /// The account's mark, if one is stored.
    pub(crate) fn get(&self, id: &str) -> Option<NotifyMark> {
        self.marks.get(id).cloned()
    }

    /// Advances one account's mark in memory. [`persist`](Self::persist) writes the batch.
    pub(crate) fn set(&mut self, id: &str, mark: NotifyMark) {
        self.marks.insert(id.to_owned(), mark);
    }

    /// Hands every in-memory mark to the preferences file, which writes it behind. A failed
    /// write keeps the marks for this session. Call once per pass, not per account, so a
    /// multi-account pass rewrites the file once.
    pub(crate) fn persist(&self) {
        let marks: BTreeMap<String, String> = self
            .marks
            .iter()
            .map(|(id, mark)| (id.clone(), mark.at.to_string()))
            .collect();
        let seen: BTreeMap<String, Vec<String>> = self
            .marks
            .iter()
            .filter_map(|(id, mark)| {
                let seen = mark.seen.as_ref()?;
                Some((id.clone(), seen.iter().cloned().collect()))
            })
            .collect();
        self.prefs.edit(move |prefs| {
            prefs.notify_marks.clone_from(&marks);
            prefs.notify_seen.clone_from(&seen);
        });
    }
}

#[cfg(test)]
mod tests {
    use engine_api::AccountId;

    use super::*;
    use crate::tests_fakes;

    const SECOND: &str = "2026-06-01T10:00:00Z";

    fn row(id: &str) -> MailListRow {
        let mut message = tests_fakes::message(id, "inbox", id);
        message.received_at = Some(SECOND.parse().unwrap());
        MailListRow::project(&AccountId::try_from("acct").unwrap(), &message)
    }

    fn mark(at: &str, seen: &[MailListRow]) -> NotifyMark {
        NotifyMark::new(at.parse().unwrap(), seen)
    }

    #[test]
    fn a_message_that_left_the_inbox_stays_seen() {
        // `a` was archived before the pass that found `b`; undoing that brings it back.
        let at = SECOND.parse().unwrap();
        let after = mark(SECOND, &[row("a")]).advanced(mark(SECOND, &[row("b")]));
        assert!(after.covers(&row("a"), at) && after.covers(&row("b"), at));
        assert!(!after.covers(&row("c"), at));
    }

    #[test]
    fn a_mark_never_moves_back() {
        // The newest message left the Inbox, so the newest one there is older than the mark.
        let held = mark(SECOND, &[row("a")]);
        let older = mark("2026-06-01T09:00:00Z", &[]);
        assert_eq!(held.clone().advanced(older), held);
    }
}
