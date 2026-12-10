//! What Save dispatches.

use super::{
    EventDraft, EventDraftScope, event_draft_view,
    times::{at, date, date_string, wall},
};
use crate::{
    EventIntent, Intent, MeetingInviteePatch, MeetingWords, RecurrenceChange,
    meeting_invitee_patch, repeat_change_of,
};

/// The intent Save dispatches, or `None` while `EventDraftView::problems` is not empty.
///
/// `words` are the catalog's for the block a meeting made elsewhere leaves in the notes: the core
/// has no locale.
///
/// The scope was settled before the editor opened, so nothing is asked here. One occurrence
/// carries its token and splits out of the series; a series edit carries where its clocks were
/// read (`times_from_occurrence`), so the series moves by as much rather than onto this
/// occurrence. A rule, a roster and a meeting belong to the series and never travel with an
/// occurrence.
#[must_use]
#[uniffi::export]
pub fn event_draft_save(draft: EventDraft, words: MeetingWords) -> Option<Intent> {
    if !event_draft_view(draft.clone()).problems.is_empty() {
        return None;
    }
    let (start, end) = draft.edges()?;
    let values = &draft.values;
    let title = values.title.trim().to_owned();
    let notes = optional_text(&values.notes);
    let location = optional_text(&values.location);
    if let Some(origin) = &draft.origin {
        let occurrence = draft.scope == EventDraftScope::Occurrence;
        let token = Some(origin.occurrence.clone()).filter(|token| !token.is_empty());
        return Some(Intent::Events {
            intent: EventIntent::Update {
                account: origin.account.clone(),
                key: origin.key.clone(),
                title: Some(title),
                start: Some(start),
                end: Some(end),
                notes: Some(notes.unwrap_or_default()),
                location: Some(location.unwrap_or_default()),
                occurrence: token.clone().filter(|_| occurrence),
                recurrence: draft.repeat_change(),
                times_from_occurrence: token.filter(|_| !occurrence),
                invitees: draft.invitee_change(),
                meeting: draft.meeting_change(words),
            },
        });
    }
    let calendar = draft.calendar();
    Some(Intent::Events {
        intent: EventIntent::Create {
            title,
            start,
            end,
            account: calendar.map(|calendar| calendar.account.clone()),
            calendar: calendar.map(|calendar| calendar.id.clone()),
            all_day: values.all_day,
            timezone: (!values.all_day && !draft.zone.is_empty()).then(|| draft.zone.clone()),
            notes,
            location,
            recurrence: match draft.repeat_change() {
                Some(RecurrenceChange::Set { rule }) => Some(rule),
                Some(RecurrenceChange::Clear) | None => None,
            },
            invitees: (draft.offers_invitees() && !values.invitees.is_empty())
                .then(|| values.invitees.clone()),
            meeting: draft.meeting_change(words),
        },
    })
}

impl EventDraft {
    /// The start and end an intent carries: wall clocks for a timed event, days for an all-day
    /// one, whose end is the day **after** the last.
    pub(super) fn edges(&self) -> Option<(String, String)> {
        let values = &self.values;
        let start = date(&values.start_date)?;
        let end = date(&values.end_date)?;
        if values.all_day {
            return Some((date_string(start), date_string(end.next_day()?)));
        }
        Some((
            wall(at(start, values.start_minutes)),
            wall(at(end, values.end_minutes)),
        ))
    }

    /// What Save sends for the rule, or `None` to leave the series alone: decided by the core's
    /// repeat rule, so a repeat changed and changed back is not a change.
    pub(super) fn repeat_change(&self) -> Option<RecurrenceChange> {
        if !self.offers_repeat() {
            return None;
        }
        let was_repeating = self
            .origin
            .as_ref()
            .is_some_and(|origin| origin.was_repeating);
        repeat_change_of(self.values.repeat.clone(), was_repeating)
    }

    /// What Save changes about who is invited, or `None` to leave the roster alone.
    pub(super) fn invitee_change(&self) -> Option<MeetingInviteePatch> {
        let origin = self.origin.as_ref()?;
        if !self.offers_invitees() {
            return None;
        }
        meeting_invitee_patch(origin.attendees.clone(), self.values.invitees.clone())
    }
}

fn optional_text(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.to_owned())
}
