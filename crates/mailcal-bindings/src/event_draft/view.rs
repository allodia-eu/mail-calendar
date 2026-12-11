//! What a client draws for a draft.

use super::{
    EventDraft, EventDraftActionBar, EventDraftMeetingRow, EventDraftScope,
    times::{DAY, STEP, at, date},
};
use crate::CalendarRow;

/// Why Save is not offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EventDraftProblem {
    /// The title is empty.
    Title,
    /// The event ends before it starts, or a day is not a date.
    Range,
}

/// One entry of a time dropdown.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventTimeChoice {
    /// Minutes since midnight.
    pub minutes: u32,
    /// How many days after the start's day it falls on; always `0` for a start.
    pub days_after: u32,
    /// For an end, how long the event would last, which the dropdown says beside the time.
    pub duration_minutes: Option<u32>,
}

/// A draft as a client draws it.
// Each flag says whether one control is drawn.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftView {
    pub scope: EventDraftScope,
    /// The calendar picked, for the header: its account address, name and colour.
    pub calendar: Option<CalendarRow>,
    /// Whether the calendar can be changed: only a new event's.
    pub can_change_calendar: bool,
    pub title: String,
    pub all_day: bool,
    /// Whether All day can be turned on or off: only on a new event, since an edit writes times
    /// in the form the stored event has.
    pub offers_all_day: bool,
    pub start_date: String,
    pub start_minutes: u32,
    pub end_date: String,
    pub end_minutes: u32,
    /// Whether the event covers more than one day, so a compact form shows the end day too.
    pub spans_days: bool,
    /// The start dropdown: every half hour, and the start itself where it is off the half hour.
    pub start_choices: Vec<EventTimeChoice>,
    /// The end dropdown: every half hour after the start for a day, each with its duration, and
    /// the end itself where it is not one of them.
    pub end_choices: Vec<EventTimeChoice>,
    /// The entry of `end_choices` the end is, if it is one.
    pub end_choice: Option<u32>,
    pub location: String,
    pub notes: String,
    pub offers_repeat: bool,
    pub offers_invitees: bool,
    /// Who organises the meeting, so the invitee field can say that typing it adds nobody.
    pub organiser: String,
    /// Whether the scheduling assistant can ask when people are busy.
    pub can_check_availability: bool,
    /// Whether it can list rooms.
    pub can_list_rooms: bool,
    pub meeting: Option<EventDraftMeetingRow>,
    /// What keeps Save from being offered, title first.
    pub problems: Vec<EventDraftProblem>,
    /// Whether the draft differs from what it opened with, so Discard asks first.
    pub changed: bool,
    /// The editor window's action bar.
    pub actions: EventDraftActionBar,
}

/// What to draw for `draft`.
#[must_use]
#[uniffi::export]
pub fn event_draft_view(draft: EventDraft) -> EventDraftView {
    let values = &draft.values;
    let start = date(&values.start_date);
    let end = date(&values.end_date);
    let mut problems = Vec::new();
    if values.title.trim().is_empty() {
        problems.push(EventDraftProblem::Title);
    }
    let in_order = match (start, end) {
        (Some(start), Some(end)) if values.all_day => end >= start,
        (Some(start), Some(end)) => at(end, values.end_minutes) > at(start, values.start_minutes),
        _ => false,
    };
    if !in_order {
        problems.push(EventDraftProblem::Range);
    }
    let duration = match (start, end) {
        (Some(start), Some(end)) if in_order && !values.all_day => u32::try_from(
            (at(end, values.end_minutes) - at(start, values.start_minutes)).whole_minutes(),
        )
        .ok(),
        _ => None,
    };
    let spans_days = match (start, end) {
        (Some(start), Some(end)) if values.all_day => end > start,
        (Some(start), Some(end)) => {
            end > start && !(values.end_minutes == 0 && start.next_day() == Some(end))
        }
        _ => false,
    };
    let end_choices = end_choices(values.start_minutes, duration);
    let end_choice = duration.and_then(|duration| {
        end_choices
            .iter()
            .position(|choice| choice.duration_minutes == Some(duration))
            .and_then(|index| u32::try_from(index).ok())
    });
    let calendar = draft.calendar().cloned();
    let can_check_availability = calendar
        .as_ref()
        .is_some_and(|calendar| calendar.can_check_availability);
    let changed = draft.values != draft.opened;
    EventDraftView {
        scope: draft.scope,
        can_change_calendar: draft.scope == EventDraftScope::New && draft.calendars.len() > 1,
        title: values.title.clone(),
        all_day: values.all_day,
        offers_all_day: draft.scope == EventDraftScope::New,
        start_date: values.start_date.clone(),
        start_minutes: values.start_minutes,
        end_date: values.end_date.clone(),
        end_minutes: values.end_minutes,
        spans_days,
        start_choices: start_choices(values.start_minutes),
        end_choices,
        end_choice,
        location: values.location.clone(),
        notes: values.notes.clone(),
        offers_repeat: draft.offers_repeat(),
        offers_invitees: draft.offers_invitees(),
        organiser: organiser(&draft),
        can_check_availability,
        can_list_rooms: calendar
            .as_ref()
            .is_some_and(|calendar| calendar.can_list_rooms),
        meeting: draft.meeting_row(),
        actions: draft.action_bar(&problems, changed, can_check_availability),
        problems,
        changed,
        calendar,
    }
}

fn organiser(draft: &EventDraft) -> String {
    match &draft.origin {
        Some(origin) => origin
            .attendees
            .iter()
            .find(|attendee| attendee.is_organizer)
            .map(|attendee| attendee.email.clone())
            .unwrap_or_default(),
        None => draft
            .calendar()
            .map(|calendar| calendar.account_address.clone())
            .unwrap_or_default(),
    }
}

fn start_choices(start: u32) -> Vec<EventTimeChoice> {
    let mut minutes: Vec<u32> = (0..DAY).step_by(STEP as usize).collect();
    if !start.is_multiple_of(STEP) && start < DAY {
        minutes.push(start);
        minutes.sort_unstable();
    }
    minutes
        .into_iter()
        .map(|minutes| EventTimeChoice {
            minutes,
            days_after: 0,
            duration_minutes: None,
        })
        .collect()
}

fn end_choices(start: u32, duration: Option<u32>) -> Vec<EventTimeChoice> {
    let mut durations: Vec<u32> = (1..=DAY / STEP).map(|step| step * STEP).collect();
    if let Some(duration) = duration.filter(|duration| !durations.contains(duration)) {
        durations.push(duration);
        durations.sort_unstable();
    }
    durations
        .into_iter()
        .map(|duration| {
            let end = start + duration;
            EventTimeChoice {
                minutes: end % DAY,
                days_after: end / DAY,
                duration_minutes: Some(duration),
            }
        })
        .collect()
}
