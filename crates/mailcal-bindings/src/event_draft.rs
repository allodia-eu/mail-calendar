//! An event being created or edited, decided once for every client (`docs/event-editor.md`).
//!
//! A client opens a draft through [`MailcalApp::event_draft_new`] or
//! [`MailcalApp::event_draft_edit`], sends each control's change through [`event_draft_change`],
//! draws [`event_draft_view`], and dispatches what [`event_draft_save`] returns. The quick-create
//! flyout and the full editor window hold the same draft, so "More options" hands it over as it
//! stands.
//!
//! [`MailcalApp::event_draft_new`]: crate::MailcalApp::event_draft_new
//! [`MailcalApp::event_draft_edit`]: crate::MailcalApp::event_draft_edit

mod actions;
mod app;
mod change;
mod meeting;
mod save;
mod times;
mod typed;
mod view;

pub use actions::{
    EventDraftAction, EventDraftActionBar, EventDraftActionBlock, EventDraftActionItem,
    EventDraftActionSection, event_draft_delete,
};
pub use change::{EventDraftChange, event_draft_change};
pub use meeting::{EventDraftMeetingOption, EventDraftMeetingRow};
pub use save::event_draft_save;
pub use typed::event_time_parse;
pub use view::{EventDraftProblem, EventDraftView, EventTimeChoice, event_draft_view};

use crate::{
    CalendarRow, EditorMeeting, EventAttendee, MeetingInvitee, RepeatDraft, RepeatSummary,
};

/// What a draft writes when it is saved, and therefore what its scope banner says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EventDraftScope {
    /// A new event.
    New,
    /// An event that does not repeat.
    Event,
    /// Every event of a repeating series.
    Series,
    /// One occurrence of a repeating series, split out of it on save.
    Occurrence,
}

/// Which of a repeating event's occurrences an edit is for: the answer to *This event · All
/// events*, given before the editor opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EventEditScope {
    /// The occurrence the person opened.
    ThisEvent,
    /// The whole series.
    AllEvents,
}

/// Where a new event starts.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EventDraftAt {
    /// The New event button: the next whole hour after `minutes` on `date`, for an hour.
    Now {
        /// Today in the display zone, `YYYY-MM-DD`.
        date: String,
        /// Minutes since midnight now, in the display zone.
        minutes: u32,
    },
    /// A slot drawn on the grid, kept exactly as drawn.
    Slot {
        /// The day, `YYYY-MM-DD`.
        date: String,
        /// Minutes since midnight the slot starts at.
        start_minutes: u32,
        /// Minutes since midnight it ends at; `1440` ends at midnight.
        end_minutes: u32,
    },
    /// A whole day, from the all-day band or a month cell.
    Day {
        /// The day, `YYYY-MM-DD`.
        date: String,
    },
}

/// The video meeting a draft holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum DraftMeetingPick {
    /// No meeting.
    #[default]
    None,
    /// The meeting the event already has that no choice makes, kept as it is.
    Current,
    /// One of the calendar's `meeting_choices`, by its id.
    Choice {
        /// The choice's id.
        id: String,
    },
}

/// What a person can change in a draft. Opened values are kept beside them, so the view can say
/// whether Discard loses anything.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftValues {
    /// The calendar picked, an index into [`EventDraft::calendars`].
    pub calendar: u32,
    pub title: String,
    pub all_day: bool,
    /// The first day, `YYYY-MM-DD`.
    pub start_date: String,
    /// Minutes since midnight. Kept while the draft is all day, so turning it off gives the
    /// times back.
    pub start_minutes: u32,
    /// The last day an all-day event covers, or the day a timed one ends on.
    pub end_date: String,
    /// Minutes since midnight; `0` on the day after the start is the start's midnight.
    pub end_minutes: u32,
    pub location: String,
    pub notes: String,
    /// The repeat controls, or `None` for "does not repeat".
    pub repeat: Option<RepeatDraft>,
    /// Who is invited, organiser excluded.
    pub invitees: Vec<MeetingInvitee>,
    /// The meeting the person picked.
    pub meeting: DraftMeetingPick,
    /// Whether they picked one, None included. Until they do, a new event takes its calendar's
    /// default meeting once somebody is invited.
    pub meeting_chosen: bool,
}

/// What an edit opened on, kept for the save.
// Each flag is the core's own, read by a different rule.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftOrigin {
    pub account: String,
    pub key: String,
    /// The occurrence the core resolved, `EventDetail::occurrence_start`; empty for a series or
    /// an event that does not repeat.
    pub occurrence: String,
    /// Everyone on the event as opened, organiser first.
    pub attendees: Vec<EventAttendee>,
    /// Whether this account organises the meeting and may change who is invited.
    pub can_edit_invitees: bool,
    /// The meeting the event had.
    pub editor_meeting: Option<EditorMeeting>,
    /// Whether the event repeats.
    pub is_recurring: bool,
    /// Whether the core handed over a repeat draft: a rule it could state and seed controls from.
    pub was_repeating: bool,
    /// The rule as the parts a sentence needs, for a series whose rule no control here can change.
    pub repeat_summary: Option<RepeatSummary>,
}

/// An event being created or edited: what the controls hold and what the draft was opened with.
/// A client keeps it and passes it back whole; it never edits a field itself.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraft {
    pub scope: EventDraftScope,
    /// What an edit opened on; `None` for a new event.
    pub origin: Option<EventDraftOrigin>,
    /// The calendars the picker lists. An edit lists only the event's own.
    pub calendars: Vec<CalendarRow>,
    /// Whether the picker names each calendar's account: while there are two or more.
    pub named: bool,
    /// The zone a timed event's wall clocks are in.
    pub zone: String,
    pub values: EventDraftValues,
    pub opened: EventDraftValues,
}

impl EventDraft {
    fn calendar(&self) -> Option<&CalendarRow> {
        usize::try_from(self.values.calendar)
            .ok()
            .and_then(|index| self.calendars.get(index))
    }

    /// Whether the roster can be changed in this draft: on a new event, where its calendar's
    /// server sends invitations; on the series of a meeting this account organises.
    fn offers_invitees(&self) -> bool {
        match (&self.origin, self.scope) {
            (_, EventDraftScope::Occurrence) => false,
            (Some(origin), _) => origin.can_edit_invitees,
            (None, _) => self.calendar().is_some_and(|calendar| calendar.can_invite),
        }
    }

    /// Whether the repeat controls are offered: never on one occurrence (a rule belongs to the
    /// series), and on a series only when the core could state its rule.
    fn offers_repeat(&self) -> bool {
        match (&self.origin, self.scope) {
            (_, EventDraftScope::Occurrence) => false,
            (Some(origin), _) => !origin.is_recurring || origin.was_repeating,
            (None, _) => true,
        }
    }
}

#[cfg(test)]
mod tests;
