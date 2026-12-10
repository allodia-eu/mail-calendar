//! The event editor's handle on the core's draft (`mailcal_bindings::EventDraft`), and the stored
//! event as the peek and the detail window read it.
//!
//! Every rule an editor follows is the core's: what a new event opens with, what moving its start
//! does to its end, which controls a scope offers, the meeting row, and what Save dispatches. This
//! keeps the one draft every control edits and tells them when it changed.

use std::{cell::RefCell, rc::Rc};

use mailcal_bindings::{
    EventAttendee, EventConference, EventDetail, EventDraft, EventDraftChange, EventDraftScope,
    EventDraftView, EventRecurrence, MeetingInvitee, MeetingWords, RepeatDraft, RepeatSummary,
};

use super::when::When;
use crate::l10n;

/// One stored event, reduced to the fields the Linux detail/editor needs.
// The four bools are the core's `EventDetail` flags, each read on its own by a different control.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EventDetails {
    pub(super) account: String,
    pub(super) key: String,
    pub(super) calendar: String,
    pub(super) calendar_name: String,
    pub(super) title: String,
    pub(super) all_day: bool,
    pub(super) timezone: String,
    pub(super) start: String,
    pub(super) end: String,
    /// The place and the notes as the server holds them, for the editor: a save keeps a meeting's
    /// link and its invitation block for every invitee.
    pub(super) location: Option<String>,
    pub(super) notes: Option<String>,
    /// The place and the notes the detail shows, without what repeats a meeting in `conferences`.
    pub(super) display_location: Option<String>,
    pub(super) display_notes: Option<String>,
    /// The meetings the event can be joined at, in the core's order (`docs/conferencing.md`).
    pub(super) conferences: Vec<EventConference>,
    pub(super) reminder_minutes: Option<i32>,
    pub(super) recurrence: Option<EventRecurrence>,
    /// The rule as the parts a sentence needs, decided by the core: see `repeat::sentence`.
    /// `None` for an event with no rule, and for one whose rule the core would not state exactly.
    pub(super) repeat_summary: Option<RepeatSummary>,
    /// The rule as the editor's controls hold it, or `None` when the core would not open it:
    /// a rule too rich to state, or one whose controls this app does not have.
    pub(super) repeat_draft: Option<RepeatDraft>,
    pub(super) is_recurring: bool,
    pub(super) can_write: bool,
    /// Whether this account organises the meeting and may change who is invited.
    pub(super) can_edit_invitees: bool,
    /// This account's own answer, when it may change it from the detail.
    pub(super) my_answer: Option<mailcal_bindings::ResponseStatus>,
    /// The occurrence this detail describes, as the **core resolved** it; empty when it
    /// describes the series, which is what an agenda row and a one-off event always do. Non-empty
    /// is what makes a write ask *This event · All events* first.
    pub(super) occurrence: String,
    /// Everyone on the event, organiser first. The organiser edits the rows that carry a `role`
    /// when `can_edit_invitees` holds; everyone else reads them.
    pub(super) attendees: Vec<EventAttendee>,
}

impl EventDetails {
    /// This event as the store holds it now, for a detail that stays open across a write; `None`
    /// when it is no longer there to read.
    pub(super) fn reread(&self, app: &mailcal_bindings::MailcalApp) -> Option<Self> {
        let detail = app.event_detail(
            self.account.clone(),
            self.key.clone(),
            Some(self.occurrence.clone()),
        )?;
        Some(Self::from_binding(detail, self.calendar_name.clone()))
    }

    pub(super) fn from_binding(detail: EventDetail, calendar_name: String) -> Self {
        Self {
            account: detail.account,
            key: detail.key,
            calendar: detail.calendar,
            calendar_name,
            title: detail.title,
            all_day: detail.all_day,
            timezone: detail.timezone,
            start: detail.start,
            end: detail.end,
            location: detail.location,
            notes: detail.notes,
            display_location: detail.display_location,
            display_notes: detail.display_notes,
            conferences: detail.conferences,
            reminder_minutes: detail.reminder_minutes,
            recurrence: detail.recurrence,
            repeat_summary: detail.repeat_summary,
            repeat_draft: detail.repeat_draft,
            is_recurring: detail.is_recurring,
            can_write: detail.can_write,
            can_edit_invitees: detail.can_edit_invitees,
            my_answer: detail.my_answer,
            occurrence: detail.occurrence_start,
            attendees: detail.attendees,
        }
    }
}

/// A control that follows the draft.
type Listener = Rc<dyn Fn(&EventDraftView)>;

/// One open editor's draft, shared by its controls. Cloning shares it.
#[derive(Clone)]
pub(super) struct EventEditor {
    when: Rc<RefCell<When>>,
    listeners: Rc<RefCell<Vec<Listener>>>,
}

impl EventEditor {
    pub(super) fn new(draft: EventDraft) -> Self {
        Self {
            when: Rc::new(RefCell::new(When::new(draft))),
            listeners: Rc::default(),
        }
    }

    /// The draft the time controls and the scheduling assistant edit in place.
    pub(super) fn when(&self) -> Rc<RefCell<When>> {
        Rc::clone(&self.when)
    }

    pub(super) fn draft(&self) -> EventDraft {
        self.when.borrow().draft().clone()
    }

    pub(super) fn view(&self) -> EventDraftView {
        self.when.borrow().view()
    }

    /// Makes `change` through the core and tells every control.
    pub(super) fn apply(&self, change: EventDraftChange) {
        self.when.borrow_mut().apply(change);
        self.changed();
    }

    /// Tells every control the draft changed, after something edited [`EventEditor::when`] itself.
    pub(super) fn changed(&self) {
        let view = self.view();
        let listeners: Vec<_> = self.listeners.borrow().iter().map(Rc::clone).collect();
        for listener in listeners {
            listener(&view);
        }
    }

    /// Calls `listener` with the view now and after every change.
    pub(super) fn follow(&self, listener: impl Fn(&EventDraftView) + 'static) {
        let listener: Listener = Rc::new(listener);
        listener(&self.view());
        self.listeners.borrow_mut().push(listener);
    }

    pub(super) fn scope(&self) -> EventDraftScope {
        self.when.borrow().draft().scope
    }

    pub(super) fn is_edit(&self) -> bool {
        self.when.borrow().draft().origin.is_some()
    }

    /// Who organises the meeting, so the invitee field can say that typing it adds nobody.
    pub(super) fn organiser(&self) -> String {
        self.view().organiser
    }

    pub(super) fn can_invite(&self) -> bool {
        self.view().offers_invitees
    }

    pub(super) fn can_check_availability(&self) -> bool {
        let view = self.view();
        view.offers_invitees && view.can_check_availability
    }

    /// The list the invitee controls hold now.
    pub(super) fn invitees(&self) -> Vec<MeetingInvitee> {
        self.when.borrow().draft().values.invitees.clone()
    }

    /// Everyone on the stored event, organiser first; nobody on a new one.
    pub(super) fn attendees(&self) -> Vec<EventAttendee> {
        self.when
            .borrow()
            .draft()
            .origin
            .as_ref()
            .map_or_default(|origin| origin.attendees.clone())
    }

    /// The account and calendar keys the core knows the picked calendar by.
    pub(super) fn calendar_keys(&self) -> Option<(String, String)> {
        self.view()
            .calendar
            .map(|calendar| (calendar.account, calendar.id))
    }

    /// The addresses on a stored meeting that no invitee control edits: its organiser and any
    /// row whose role the editor cannot state.
    pub(super) fn unedited_addresses(&self) -> Vec<String> {
        self.attendees()
            .into_iter()
            .filter(|attendee| !attendee.is_organizer && attendee.role.is_none())
            .map(|attendee| attendee.email)
            .collect()
    }

    pub(super) fn zone(&self) -> String {
        self.when.borrow().draft().zone.clone()
    }

    /// The repeat controls as the draft holds them.
    pub(super) fn repeat(&self) -> Option<RepeatDraft> {
        self.when.borrow().draft().values.repeat.clone()
    }

    /// The start and end of the stored timed event being edited, so its own busy time is not a
    /// clash in the scheduling assistant.
    pub(super) fn original_span(&self) -> Option<(String, String)> {
        let when = self.when.borrow();
        let draft = when.draft();
        let opened = &draft.opened;
        (draft.origin.is_some() && !opened.all_day).then(|| {
            let wall = |day: &str, minutes: u32| {
                format!("{day}T{:02}:{:02}:00", minutes / 60, minutes % 60)
            };
            (
                wall(&opened.start_date, opened.start_minutes),
                wall(&opened.end_date, opened.end_minutes),
            )
        })
    }
}

/// The catalog's words for the block a meeting made elsewhere leaves in the notes, in the app's
/// language: the core has no locale.
pub(crate) fn meeting_words() -> MeetingWords {
    MeetingWords {
        meeting: l10n::event_video_meeting().to_owned(),
        join: l10n::event_join().to_owned(),
        meeting_id: l10n::event_meeting_id().to_owned(),
        passcode: l10n::event_meeting_passcode().to_owned(),
        dial_in: l10n::event_meeting_dial_in().to_owned(),
        dial_in_code: l10n::event_meeting_conference_id().to_owned(),
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
pub(super) mod tests;
