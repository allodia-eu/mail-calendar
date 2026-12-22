//! Calendar actions and refresh coordination on the top-level Relm4 model.

use mailcal_bindings::{
    EventDraft, EventIntent, Intent, InvitationResponse, MailcalApp, event_draft_delete,
    event_draft_save,
};

use super::{
    AppModel, PrimaryView,
    calendar::{CalendarModel, EventIdentity, PaneInput, meeting_words},
};
use crate::l10n;

/// Allows one retry after account discovery without coupling calendar sync to mail streaming.
#[derive(Default)]
pub(super) struct CalendarRefreshGate {
    mailbox_ready: bool,
    retry_pending: bool,
}

impl CalendarRefreshGate {
    pub(super) fn calendar_opened(&mut self) -> bool {
        if self.mailbox_ready {
            return true;
        }
        self.retry_pending = true;
        false
    }

    pub(super) fn mailbox_updated(
        &mut self,
        calendar_visible: bool,
        account_connected: bool,
    ) -> bool {
        if !account_connected {
            return false;
        }
        self.mailbox_ready = true;
        let retry_pending = std::mem::take(&mut self.retry_pending);
        calendar_visible && retry_pending
    }

    /// A session timer only reaches the provider after at least one account has connected.
    pub(super) const fn periodic_refresh(&self) -> bool {
        self.mailbox_ready
    }
}

impl AppModel {
    /// Moves the grid, then reads the calendar pane again: the grid has come to rest on other
    /// days, so the mini month follows it (`docs/calendar-pane.md`, rule 12).
    pub(super) fn move_calendar(&mut self, change: impl FnOnce(&mut CalendarModel, &MailcalApp)) {
        if let Some(app) = self.app.clone() {
            change(&mut self.calendar, &app);
            self.calendar_side.pull(&app, &self.calendar);
        }
    }

    pub(super) fn calendar_pane(&mut self, input: PaneInput) {
        if let Some(app) = self.app.clone() {
            self.calendar_side.input(&app, &mut self.calendar, input);
        }
    }

    pub(super) fn pull_calendar_pane(&mut self) {
        if let Some(app) = self.app.clone() {
            self.calendar_side.pull(&app, &self.calendar);
        }
    }

    pub(super) fn delete_calendar_event(&mut self, event: EventIdentity) {
        self.dispatch(Intent::Events {
            intent: EventIntent::Delete {
                account: event.account,
                key: event.key,
                // Empty means the whole series: the surface drew no single occurrence, or the user
                // answered *All events*, which clears it.
                occurrence: Some(event.occurrence).filter(|at| !at.is_empty()),
            },
        });
        self.calendar.dismiss_dialog();
    }

    /// Answers a meeting from its event, for the whole meeting (`docs/calendar.md`).
    pub(super) fn respond_to_event(
        &mut self,
        event: EventIdentity,
        response: InvitationResponse,
        reply_subject: String,
    ) {
        self.dispatch(Intent::Events {
            intent: EventIntent::Respond {
                account: event.account,
                key: event.key,
                response,
                reply_subject: Some(reply_subject),
            },
        });
        // A decline takes the meeting off the calendar, so its detail closed with it; any other
        // answer leaves the detail open to show the answer once the server holds it.
        if matches!(response, InvitationResponse::Decline) {
            self.calendar.dismiss_dialog();
        }
    }

    pub(super) fn show_calendar(&mut self) {
        self.primary = PrimaryView::Calendar;
        self.pull_calendar_pane();
        if self.calendar_refresh.calendar_opened() {
            self.dispatch(Intent::RefreshCalendar);
        }
    }

    pub(super) fn pull_mailbox(&mut self, app: &MailcalApp) {
        self.snapshot.replace(app.mailbox_list());
        self.search.follow_core(app.search_in_force());
        // A selected row that is no longer listed (archived, deleted, or filtered away by a
        // folder change or a search) leaves the selection with it, so an action can never reach
        // a message nobody can see (`docs/list-selection.md`, rule 4).
        self.selection.retain_listed(&self.snapshot.rows);
        let account_connected = self
            .snapshot
            .accounts
            .iter()
            .any(|account| !app.connection_info(account.id.clone()).is_empty());
        if self
            .calendar_refresh
            .mailbox_updated(self.primary == PrimaryView::Calendar, account_connected)
        {
            app.dispatch(Intent::RefreshCalendar);
        }
        #[cfg(any(debug_assertions, feature = "dev-harness"))]
        self.apply_debug_open_hook();
    }

    pub(super) fn request_delete_event(&mut self, event: EventIdentity) {
        if let Some(app) = &self.app {
            self.calendar.request_delete(app, event);
        }
    }

    /// Runs `step` on the calendar with the core it asks, once there is one.
    pub(super) fn with_calendar(&mut self, step: impl FnOnce(&MailcalApp, &mut CalendarModel)) {
        if let Some(app) = &self.app {
            step(app, &mut self.calendar);
        }
    }

    /// Dispatches what the core makes of the saved draft; the form refused a draft the core would
    /// not save before it got here. The form has closed either way, so the dialog goes too.
    pub(super) fn save_event(&mut self, draft: EventDraft) {
        if let Some(intent) = event_draft_save(draft, meeting_words()) {
            self.dispatch(intent);
        } else {
            self.notice = Some(l10n::event_editor_invalid().to_owned());
        }
        self.calendar.dismiss_dialog();
    }

    /// The editor window's Delete, already confirmed: the core names what it removes.
    pub(super) fn delete_event_draft(&mut self, draft: EventDraft) {
        if let Some(intent) = event_draft_delete(draft) {
            self.dispatch(intent);
        }
        self.calendar.dismiss_dialog();
    }
}

#[cfg(test)]
mod tests {
    use super::CalendarRefreshGate;

    #[test]
    fn mailbox_streaming_can_only_trigger_one_deferred_calendar_retry() {
        let mut gate = CalendarRefreshGate::default();
        assert!(!gate.calendar_opened());
        assert!(!gate.mailbox_updated(true, false));
        assert!(gate.mailbox_updated(true, true));
        assert!(!gate.mailbox_updated(true, true));
        assert!(!gate.mailbox_updated(true, true));
    }

    #[test]
    fn an_already_ready_mailbox_needs_no_deferred_retry() {
        let mut gate = CalendarRefreshGate::default();
        assert!(!gate.mailbox_updated(false, true));
        assert!(gate.calendar_opened());
        assert!(!gate.mailbox_updated(true, true));
    }

    #[test]
    fn the_session_timer_waits_for_an_account_then_keeps_refreshing() {
        let mut gate = CalendarRefreshGate::default();
        assert!(!gate.periodic_refresh());
        assert!(!gate.mailbox_updated(false, true));
        assert!(gate.periodic_refresh());
        assert!(gate.periodic_refresh());
    }
}
