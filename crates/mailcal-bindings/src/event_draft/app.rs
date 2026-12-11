//! Opening a draft, and asking what a series save costs: the reads a draft needs from the store.

use time::Duration;

use super::{
    DraftMeetingPick, EventDraft, EventDraftAt, EventDraftOrigin, EventDraftScope,
    EventDraftValues, EventEditScope, event_draft_save,
    times::{HOUR, at, date, date_string, next_hour, parse_wall, split},
};
use crate::{
    CalendarRow, EventDetail, EventIntent, Intent, MailcalApp, MeetingInvitee, MeetingInviteeKind,
    MeetingWords, ProposedEdit, SeriesEditWarning,
};

/// Where an all-day event's hidden times sit, so turning all day off gives it an hour to show.
const MORNING: u32 = 9 * HOUR;

#[uniffi::export]
impl MailcalApp {
    /// A new event at `at`, on the default calendar; `None` when no calendar can take one.
    #[must_use]
    pub fn event_draft_new(&self, at: EventDraftAt) -> Option<EventDraft> {
        let offered = self.new_event_calendars();
        let calendars: Vec<CalendarRow> = offered
            .groups
            .into_iter()
            .flat_map(|group| group.calendars)
            .collect();
        let calendar = calendars
            .iter()
            .position(|calendar| calendar.is_default)
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0);
        if calendars.is_empty() {
            return None;
        }
        let values = new_values(at, calendar)?;
        Some(EventDraft {
            scope: EventDraftScope::New,
            origin: None,
            calendars,
            named: offered.named,
            zone: self.timezone_settings().active,
            opened: values.clone(),
            values,
        })
    }

    /// An edit of the stored event `account` + `key`, opened from the occurrence `occurrence`
    /// (the token the clicked surface carried) for `scope`; `None` when the event is gone or
    /// cannot be written.
    ///
    /// `scope` is read only for a repeating event the core resolved the occurrence of; anything
    /// else is an edit of the event or of its whole series.
    #[must_use]
    pub fn event_draft_edit(
        &self,
        account: String,
        key: String,
        occurrence: Option<String>,
        scope: EventEditScope,
    ) -> Option<EventDraft> {
        let detail = self.event_detail(account, key, occurrence)?;
        if !detail.can_write {
            return None;
        }
        let calendar = self
            .new_event_calendars()
            .groups
            .into_iter()
            .chain(self.calendar_groups())
            .flat_map(|group| group.calendars)
            .find(|row| row.account == detail.account && row.id == detail.calendar)?;
        let scope = match (
            detail.is_recurring,
            detail.occurrence_start.is_empty(),
            scope,
        ) {
            (false, ..) => EventDraftScope::Event,
            (true, false, EventEditScope::ThisEvent) => EventDraftScope::Occurrence,
            (true, ..) => EventDraftScope::Series,
        };
        let values = edit_values(&detail)?;
        Some(EventDraft {
            scope,
            calendars: vec![calendar],
            named: true,
            zone: detail.timezone.clone(),
            opened: values.clone(),
            values,
            origin: Some(EventDraftOrigin {
                account: detail.account,
                key: detail.key,
                occurrence: detail.occurrence_start,
                attendees: detail.attendees,
                can_edit_invitees: detail.can_edit_invitees,
                editor_meeting: detail.editor_meeting,
                is_recurring: detail.is_recurring,
                was_repeating: detail.repeat_draft.is_some(),
                repeat_summary: detail.repeat_summary,
            }),
        })
    }

    /// What saving `draft` over its whole series would cost the occurrences changed on their own,
    /// or `None` when there is nothing to say: show it between Save and the write. Always `None`
    /// for a draft that is not a series edit.
    #[must_use]
    pub fn event_draft_series_warning(&self, draft: EventDraft) -> Option<SeriesEditWarning> {
        if draft.scope != EventDraftScope::Series {
            return None;
        }
        let Some(Intent::Events {
            intent:
                EventIntent::Update {
                    account,
                    key,
                    title,
                    start,
                    end,
                    notes,
                    location,
                    recurrence,
                    ..
                },
        }) = event_draft_save(draft, no_words())
        else {
            return None;
        };
        self.series_edit_warning(
            account,
            key,
            ProposedEdit {
                title,
                start,
                end,
                notes,
                location,
                // A rule change is the edit some providers answer by discarding every override,
                // so the warning is asked knowing about it.
                recurrence,
            },
        )
    }
}

/// The values a new event at `at` opens with.
pub(super) fn new_values(at_: EventDraftAt, calendar: u32) -> Option<EventDraftValues> {
    let (all_day, start, end) = match at_ {
        EventDraftAt::Now { date: day, minutes } => {
            let start = at(date(&day)?, next_hour(minutes));
            (false, start, start + Duration::minutes(i64::from(HOUR)))
        }
        EventDraftAt::Slot {
            date: day,
            start_minutes,
            end_minutes,
        } => {
            let day = date(&day)?;
            (false, at(day, start_minutes), at(day, end_minutes))
        }
        EventDraftAt::Day { date: day } => {
            let day = date(&day)?;
            (true, at(day, MORNING), at(day, MORNING + HOUR))
        }
    };
    let ((start_date, start_minutes), (end_date, end_minutes)) = (split(start), split(end));
    Some(EventDraftValues {
        calendar,
        title: String::new(),
        all_day,
        start_date: date_string(start_date),
        start_minutes,
        end_date: date_string(end_date),
        end_minutes,
        location: String::new(),
        notes: String::new(),
        repeat: None,
        invitees: Vec::new(),
        meeting: DraftMeetingPick::None,
        meeting_chosen: false,
    })
}

/// The values an edit of `detail` opens with. An all-day event's stored end is the day after its
/// last, and the draft holds the last.
fn edit_values(detail: &EventDetail) -> Option<EventDraftValues> {
    let start = parse_wall(&detail.start)?;
    let end = parse_wall(&detail.end)?;
    let ((start_date, start_minutes), (end_date, end_minutes)) = if detail.all_day {
        let last = end
            .date()
            .previous_day()
            .unwrap_or(end.date())
            .max(start.date());
        ((start.date(), MORNING), (last, MORNING + HOUR))
    } else {
        (split(start), split(end))
    };
    let invitees = detail
        .attendees
        .iter()
        .filter(|_| detail.can_edit_invitees)
        .filter(|attendee| !attendee.is_organizer)
        .filter_map(|attendee| {
            Some(MeetingInvitee {
                name: Some(attendee.name.clone()).filter(|name| !name.is_empty()),
                email: attendee.email.clone(),
                role: attendee.role?,
                kind: attendee.is_room.then_some(MeetingInviteeKind::Room),
            })
        })
        .collect();
    let meeting = match &detail.editor_meeting {
        None => DraftMeetingPick::None,
        Some(meeting) => meeting
            .choice
            .clone()
            .map_or(DraftMeetingPick::Current, |id| DraftMeetingPick::Choice {
                id,
            }),
    };
    Some(EventDraftValues {
        calendar: 0,
        title: detail.title.clone(),
        all_day: detail.all_day,
        start_date: date_string(start_date),
        start_minutes,
        end_date: date_string(end_date),
        end_minutes,
        location: detail.location.clone().unwrap_or_default(),
        notes: detail.notes.clone().unwrap_or_default(),
        repeat: detail.repeat_draft.clone(),
        invitees,
        meeting,
        meeting_chosen: false,
    })
}

/// The series warning reads the save's shape, never the meeting's words.
fn no_words() -> MeetingWords {
    MeetingWords {
        meeting: String::new(),
        join: String::new(),
        meeting_id: String::new(),
        passcode: String::new(),
        dial_in: String::new(),
        dial_in_code: String::new(),
    }
}
