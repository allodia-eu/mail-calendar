//! What each control does to a draft.

use time::Duration;

use super::{
    DraftMeetingPick, EventDraft, EventDraftScope, EventDraftValues,
    times::{DAY, HOUR, at, date, date_string, minutes_between, split},
};
use crate::{MeetingInvitee, RepeatDraft};

/// One control's change.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EventDraftChange {
    Title {
        title: String,
    },
    /// Another calendar, by its index in [`EventDraft::calendars`]. Only a new event moves.
    Calendar {
        index: u32,
    },
    AllDay {
        all_day: bool,
    },
    /// The first day, `YYYY-MM-DD`. The end moves with it, so the event keeps its length.
    StartDate {
        date: String,
    },
    /// The start time, minutes since midnight. The end moves with it, as above.
    StartTime {
        minutes: u32,
    },
    /// The last day, `YYYY-MM-DD`.
    EndDate {
        date: String,
    },
    /// The end time on the end day, minutes since midnight.
    EndTime {
        minutes: u32,
    },
    /// An end picked from `EventDraftView::end_choices`: this many minutes after the start.
    EndAfter {
        minutes: u32,
    },
    Location {
        location: String,
    },
    Notes {
        notes: String,
    },
    /// The repeat controls, or `None` for "does not repeat". Ignored where they are not offered.
    Repeat {
        repeat: Option<RepeatDraft>,
    },
    /// The invitee list, organiser excluded. Ignored where it is not offered.
    Invitees {
        invitees: Vec<MeetingInvitee>,
    },
    /// The person's pick in the video meeting row.
    Meeting {
        pick: DraftMeetingPick,
    },
}

/// `draft` with `change` made. A change the draft cannot take (a day that is not a date, a
/// control its scope does not offer) leaves it as it was.
#[must_use]
#[uniffi::export]
pub fn event_draft_change(draft: EventDraft, change: EventDraftChange) -> EventDraft {
    let mut draft = draft;
    let offers_repeat = draft.offers_repeat();
    let offers_invitees = draft.offers_invitees();
    let calendars = draft.calendars.len();
    let new = draft.scope == EventDraftScope::New;
    let values = &mut draft.values;
    match change {
        EventDraftChange::Title { title } => values.title = title,
        EventDraftChange::Calendar { index } => {
            if new && usize::try_from(index).is_ok_and(|index| index < calendars) {
                values.calendar = index;
            }
        }
        // An edit keeps the stored event's form: the write holds times in it.
        EventDraftChange::AllDay { all_day } if new => set_all_day(values, all_day),
        EventDraftChange::AllDay { .. } => {}
        EventDraftChange::StartDate { date: day } => {
            if let (Some(day), Some(old)) = (date(&day), date(&values.start_date)) {
                move_start(
                    values,
                    at(day, values.start_minutes),
                    at(old, values.start_minutes),
                );
            }
        }
        EventDraftChange::StartTime { minutes } => {
            if let Some(day) = date(&values.start_date) {
                let old = at(day, values.start_minutes);
                move_start(values, at(day, minutes.min(DAY - 1)), old);
            }
        }
        EventDraftChange::EndDate { date: day } => {
            if let Some(day) = date(&day) {
                values.end_date = date_string(day);
            }
        }
        EventDraftChange::EndTime { minutes } => values.end_minutes = minutes.min(DAY - 1),
        EventDraftChange::EndAfter { minutes } => {
            if let Some(day) = date(&values.start_date) {
                let end = at(day, values.start_minutes) + Duration::minutes(i64::from(minutes));
                (values.end_date, values.end_minutes) = day_and_minutes(end);
            }
        }
        EventDraftChange::Location { location } => values.location = location,
        EventDraftChange::Notes { notes } => values.notes = notes,
        EventDraftChange::Repeat { repeat } => {
            if offers_repeat {
                values.repeat = repeat;
            }
        }
        EventDraftChange::Invitees { invitees } => {
            if offers_invitees {
                values.invitees = invitees;
            }
        }
        EventDraftChange::Meeting { pick } => {
            values.meeting = pick;
            values.meeting_chosen = true;
        }
    }
    draft
}

/// Moves the start from `old` to `start`, and the end by as much, so the event keeps its length.
fn move_start(
    values: &mut EventDraftValues,
    start: time::PrimitiveDateTime,
    old: time::PrimitiveDateTime,
) {
    let shift = Duration::minutes(minutes_between(old, start));
    (values.start_date, values.start_minutes) = day_and_minutes(start);
    if let Some(end_day) = date(&values.end_date) {
        (values.end_date, values.end_minutes) =
            day_and_minutes(at(end_day, values.end_minutes) + shift);
    }
}

/// Turning all day on keeps the days a timed event touches, and one ending at midnight does not
/// touch the day after. Turning it off gives back the times it had; an end no later than the
/// start becomes an hour after it.
fn set_all_day(values: &mut EventDraftValues, all_day: bool) {
    let (Some(start), Some(end)) = (date(&values.start_date), date(&values.end_date)) else {
        return;
    };
    if all_day && !values.all_day {
        let last = if values.end_minutes == 0 && end > start {
            end.previous_day().unwrap_or(end)
        } else {
            end
        };
        values.end_date = date_string(last.max(start));
    } else if !all_day && values.all_day {
        let from = at(start, values.start_minutes);
        if at(end, values.end_minutes) <= from {
            (values.end_date, values.end_minutes) =
                day_and_minutes(from + Duration::minutes(i64::from(HOUR)));
        }
    }
    values.all_day = all_day;
}

fn day_and_minutes(at: time::PrimitiveDateTime) -> (String, u32) {
    let (day, minutes) = split(at);
    (date_string(day), minutes)
}
