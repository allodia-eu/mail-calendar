//! Calendar-write status: turning a write's [`Reconciled`] outcome into the
//! [`CalendarWriteStatus`] the host shows, and the status accessors. Split out of
//! `calendar_ops.rs` to keep each file under the 500-line limit; an `impl App` block here
//! reuses the runtime's fields, and the write ops in `calendar_ops.rs` call back into it.

use engine_api::{AccountId, ApiError, Provider, Reconciled};

use crate::{App, CalendarWriteStatus, Surface};

impl<P: Provider> App<P> {
    /// Turns a write's [`Reconciled`] outcome into the [`CalendarWriteStatus`] the host shows.
    ///
    /// The one dangerous mistake here is re-issuing the write, so this never does. Anything but
    /// [`Reconciled::Applied`] means the write **already landed on the server** and only the
    /// local copy is stale. Nothing here re-reads it: the engine owns that.
    ///
    /// - `Applied`: the store holds the server's copy. [`Saved`](CalendarWriteStatus::Saved).
    /// - `Busy`: another pass held the event scope through every attempt the engine made. The
    ///   engine has recorded the re-read as owed, and the next calendar pass of this app's engine
    ///   reads it as it ends, before the refresh that ran the pass redraws the grid. The write is
    ///   [`Saved`](CalendarWriteStatus::Saved). A read that then fails, or another process on the
    ///   same store, leaves the store stale until the next sync.
    /// - `Failed`: the post-write delta failed. The change is on the server but the local view is
    ///   unconfirmed, so we surface [`Unconfirmed`](CalendarWriteStatus::Unconfirmed), *not* "your
    ///   change was not saved"; the next full sync heals the store.
    pub(crate) fn settle_calendar_write(
        account: &AccountId,
        reconciled: Reconciled,
    ) -> CalendarWriteStatus {
        let account_handle = mailcal_account::account_log_handle(account.as_str());
        match reconciled {
            Reconciled::Applied(_) => {
                log::info!("calendar write reconciled for [{account_handle}]");
                CalendarWriteStatus::Saved
            }
            Reconciled::Busy => {
                log::info!(
                    "calendar write busy for [{account_handle}]; the next calendar pass will read it"
                );
                CalendarWriteStatus::Saved
            }
            Reconciled::Failed(err) => {
                log::warn!(
                    "calendar write reconciliation failed for [{account_handle}]: {}",
                    failure_words(&err)
                );
                CalendarWriteStatus::Unconfirmed
            }
            _ => {
                log::warn!("unknown calendar write reconciliation result for [{account_handle}]");
                CalendarWriteStatus::Unconfirmed
            }
        }
    }

    /// The most recent calendar write's status (pulled after a [`Surface::CalendarStatus`]
    /// signal). See [`CalendarWriteStatus`]; in particular, `Unconfirmed` does not mean the save
    /// was lost.
    #[must_use]
    pub fn calendar_write_status(&self) -> CalendarWriteStatus {
        *self
            .calendar_write_status
            .lock()
            .expect("calendar-write-status mutex poisoned")
    }

    /// Sets the calendar-write status, signalling [`Surface::CalendarStatus`] only when the
    /// value actually changes: so a steady stream of writes doesn't churn the host, and a
    /// full refresh that clears a stale failure fires exactly once.
    pub(crate) fn set_calendar_write_status(&self, status: CalendarWriteStatus) {
        let mut current = self
            .calendar_write_status
            .lock()
            .expect("calendar-write-status mutex poisoned");
        if *current != status {
            *current = status;
            drop(current);
            self.observer.surface_changed(Surface::CalendarStatus);
        }
    }

    /// Settles a calendar write the host sent but this core could not read, such as an invitee
    /// that is not an address. The editor that sent it waits on this status, so the write ends as
    /// [`CalendarWriteStatus::NotSaved`] rather than vanishing.
    pub fn refuse_calendar_write(&self) {
        self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
    }

    /// The reason `error` stopped a calendar answer, settling it as
    /// [`Unconfirmed`](CalendarWriteStatus::Unconfirmed) where the write may have landed. The
    /// answer's own wrapper settles every other failure as not saved.
    pub(crate) fn answer_write_failed(&self, error: &ApiError) -> String {
        self.answer_step_failed(
            error,
            "the answer could not be stored on the calendar",
            "the answer may have been stored on the calendar",
        )
    }

    /// [`Self::answer_write_failed`] for the write that puts the invitation's meeting on the
    /// calendar before it is answered.
    pub(crate) fn invitation_store_failed(&self, error: &ApiError) -> String {
        self.answer_step_failed(
            error,
            "the meeting could not be added to your calendar",
            "the meeting may have been added to your calendar",
        )
    }

    fn answer_step_failed(&self, error: &ApiError, failed: &str, unsure: &str) -> String {
        if error.may_have_applied() {
            self.set_calendar_write_status(CalendarWriteStatus::Unconfirmed);
            format!("{unsure}, but the server did not confirm it")
        } else {
            format!("{failed}: {}", failure_words(error))
        }
    }

    /// Settles a calendar answer that did not happen: not saved, unless its write may have
    /// landed and already said so.
    pub(crate) fn answer_failed(&self) {
        if self.calendar_write_status() != CalendarWriteStatus::Unconfirmed {
            self.set_calendar_write_status(CalendarWriteStatus::NotSaved);
        }
    }
}

/// Why `error` stopped a write, in words that carry nothing of the server's: its failure class.
/// The engine's rendering holds the provider's detail, and a server's error body can name the
/// resource written, whose address carries the meeting's `UID`.
pub(crate) fn failure_words(error: &ApiError) -> &'static str {
    crate::connectivity::provider_error_of(error).map_or("a failure on this device", |provider| {
        crate::outbox_ops::class_words(provider.class())
    })
}
