//! Snapshot pull-accessors and outgoing-send status.
//!
//! Split out of `lib.rs` to keep it under the size limit; an `impl App` block reusing the
//! runtime's fields. Each accessor returns the current immutable snapshot a host pulls after
//! the matching `surface_changed` signal.

use std::{collections::HashSet, sync::atomic::Ordering};

use engine_api::Provider;
use mailcal_rules::{CalendarSnapshot, ReadingSnapshot, TimeZoneSnapshot};
use mailcal_viewmodel::MailboxListSnapshot;

use crate::{App, ReaderId, SendStatus};

impl<P: Provider> App<P> {
    /// The current mailbox-list snapshot (pulled after a `surface_changed` signal).
    #[must_use]
    pub fn mailbox_list(&self) -> MailboxListSnapshot {
        // The first need for an account's answer to what its rules offer is its mail being shown
        // (`docs/mail-rules.md`, rule 24): a row menu built before it would lack Create rule.
        self.ask_offers_in_view();
        self.mailbox_list.get()
    }

    /// The unified Inbox's unread count, read without asking anything: what a background pass
    /// reads after it ends, when no mail is being shown.
    #[must_use]
    pub fn unified_unread(&self) -> u32 {
        self.mailbox_list.read(|snapshot| snapshot.unified_unread)
    }

    /// The current calendar agenda snapshot (pulled after a `Surface::Calendar` signal), without
    /// the events of a hidden calendar.
    ///
    /// Visibility is applied here, at read time, as the grid's page query applies it: hiding a
    /// calendar redraws both from memory, with no store read and no sync.
    #[must_use]
    pub fn calendar_list(&self) -> CalendarSnapshot {
        let mut snapshot = self.calendar.get();
        let cache = self.calendar_cache.lock().expect("calendar cache poisoned");
        let calendars = self.resolved_calendars(&cache);
        let shown: HashSet<(&str, &str)> =
            crate::calendar_cache::filter_visible(&cache.occurrences, &calendars)
                .into_iter()
                .map(|occurrence| (occurrence.account.as_str(), occurrence.event.as_str()))
                .collect();
        snapshot
            .events
            .retain(|row| shown.contains(&(row.account.as_str(), row.key.as_str())));
        snapshot
    }

    /// The reading **pane**'s snapshot (pulled after a `Surface::Reading` signal): the open
    /// message's key and its fetched, sanitised body.
    #[must_use]
    pub fn reading_view(&self) -> ReadingSnapshot {
        self.reading_view_in(&ReaderId::Pane)
    }

    /// One reader's snapshot: the pane's, or a detached reading window's
    /// (`docs/reading-window.md`).
    ///
    /// A signal announces that *some* reader's body changed, so every open reader re-pulls its
    /// own. An unknown or closed reader reads as the empty snapshot, never as another reader's.
    #[must_use]
    pub fn reading_view_in(&self, reader: &ReaderId) -> ReadingSnapshot {
        self.reading.get(reader)
    }

    /// The current display-timezone setting (pulled after a `Surface::Settings` signal):
    /// the active zone and any pending device-zone change the host prompts on.
    #[must_use]
    pub fn timezone_settings(&self) -> TimeZoneSnapshot {
        self.timezone
            .lock()
            .expect("timezone mutex poisoned")
            .snapshot()
    }

    /// The current outgoing-send status (pulled after a [`Surface::Sending`](crate::Surface)
    /// signal).
    #[must_use]
    pub fn send_status(&self) -> SendStatus {
        self.send_status.get()
    }

    /// Records the outgoing-send status and signals [`Surface::Sending`] so a host can
    /// update its "sending…" → "sent" hint. Bumps and returns the new send-status
    /// generation, which the terminal auto-clear uses as its staleness guard.
    pub(crate) fn set_send_status(&self, status: SendStatus) -> u64 {
        self.send_status.publish(status);
        self.send_status_generation.fetch_add(1, Ordering::SeqCst) + 1
    }
}
