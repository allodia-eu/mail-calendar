//! The draft's video meeting row (`docs/conferencing.md`, rules 9 to 14): which meetings it
//! offers, what it shows, and what a save sends.

use super::{DraftMeetingPick, EventDraft, EventDraftScope};
use crate::{MeetingChange, MeetingOption, MeetingWords};

/// One entry of the video meeting row.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftMeetingOption {
    /// What picking it sends back as `EventDraftChange::Meeting`.
    pub pick: DraftMeetingPick,
    /// The service's brand name. `None` for [`DraftMeetingPick::None`], which the client words as
    /// "None", and for a meeting the event has that nothing names, worded "Video meeting".
    pub name: Option<String>,
    /// The account a choice is made through, so two work accounts are two entries a person can
    /// tell apart.
    pub through: Option<String>,
}

/// The video meeting row, when the draft has one.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftMeetingRow {
    /// None first, then the event's own meeting where the calendar does not offer it, then the
    /// calendar's choices.
    pub options: Vec<EventDraftMeetingOption>,
    /// The entry the row shows, an index into `options`.
    pub selected: u32,
    /// Whether the row says the link is made when the event is saved: it holds a choice the
    /// event does not have yet.
    pub announces: bool,
}

impl EventDraft {
    /// The meeting this draft opened with.
    fn opened_meeting(&self) -> DraftMeetingPick {
        match self
            .origin
            .as_ref()
            .and_then(|origin| origin.editor_meeting.as_ref())
        {
            None => DraftMeetingPick::None,
            Some(meeting) => meeting
                .choice
                .clone()
                .map_or(DraftMeetingPick::Current, |id| DraftMeetingPick::Choice {
                    id,
                }),
        }
    }

    fn meeting_choices(&self) -> &[MeetingOption] {
        self.calendar()
            .map_or(&[], |calendar| calendar.meeting_choices.as_slice())
    }

    /// `pick` as the calendar allows it: one it does not offer goes back to None (rule 9), unless
    /// it is what the draft opened with.
    fn allowed(&self, pick: &DraftMeetingPick) -> DraftMeetingPick {
        let DraftMeetingPick::Choice { id } = pick else {
            return pick.clone();
        };
        if *pick == self.opened_meeting() || self.meeting_choices().iter().any(|c| c.id == *id) {
            return pick.clone();
        }
        DraftMeetingPick::None
    }

    /// What the row shows and a save reads (rule 10): the person's pick once they made one, and
    /// until then, on a new event with somebody invited, the calendar's default. An event being
    /// edited keeps the meeting it has.
    pub(super) fn held_meeting(&self) -> DraftMeetingPick {
        let values = &self.values;
        let held = if self.origin.is_some() || values.meeting_chosen {
            values.meeting.clone()
        } else {
            self.calendar()
                .filter(|calendar| !values.invitees.is_empty() && calendar.can_invite)
                .and_then(|calendar| calendar.default_meeting.clone())
                .map_or(DraftMeetingPick::None, |id| DraftMeetingPick::Choice { id })
        };
        self.allowed(&held)
    }

    /// The row, or `None` where it is not drawn: on one occurrence (a meeting belongs to the
    /// series, and the core refuses one sent with an occurrence), and where the calendar offers
    /// no meeting and the event has none to take off.
    pub(super) fn meeting_row(&self) -> Option<EventDraftMeetingRow> {
        if self.scope == EventDraftScope::Occurrence {
            return None;
        }
        let choices = self.meeting_choices();
        let current = self
            .origin
            .as_ref()
            .and_then(|origin| origin.editor_meeting.as_ref());
        if choices.is_empty() && current.is_none() {
            return None;
        }
        let own = current
            .filter(|meeting| {
                !choices
                    .iter()
                    .any(|c| Some(&c.id) == meeting.choice.as_ref())
            })
            .map(|meeting| EventDraftMeetingOption {
                pick: self.opened_meeting(),
                name: meeting.name.clone(),
                through: None,
            });
        let options: Vec<EventDraftMeetingOption> = std::iter::once(EventDraftMeetingOption {
            pick: DraftMeetingPick::None,
            name: None,
            through: None,
        })
        .chain(own)
        .chain(choices.iter().map(|choice| EventDraftMeetingOption {
            pick: DraftMeetingPick::Choice {
                id: choice.id.clone(),
            },
            name: Some(choice.name.clone()),
            through: choice.through.clone(),
        }))
        .collect();
        let held = self.held_meeting();
        let selected = options
            .iter()
            .position(|option| option.pick == held)
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0);
        Some(EventDraftMeetingRow {
            options,
            selected,
            announces: matches!(held, DraftMeetingPick::Choice { .. })
                && held != self.opened_meeting(),
        })
    }

    /// What a save does to the meeting, or `None` to leave it alone: None takes the event's
    /// meeting off, a choice replaces it, and the row as it opened changes nothing.
    pub(super) fn meeting_change(&self, words: MeetingWords) -> Option<MeetingChange> {
        if self.scope == EventDraftScope::Occurrence {
            return None;
        }
        let held = self.held_meeting();
        if held == self.opened_meeting() {
            return None;
        }
        match held {
            DraftMeetingPick::None => self.origin.is_some().then_some(MeetingChange::Remove),
            DraftMeetingPick::Current => None,
            DraftMeetingPick::Choice { id } => Some(MeetingChange::Set { choice: id, words }),
        }
    }
}
