//! Pure calendar editor state and provider-neutral intent construction.

use mailcal_bindings::{
    EditorMeeting, EventAttendee, EventConference, EventDetail, EventIntent, EventRecurrence,
    Intent, MeetingInvitee, MeetingInviteeKind, MeetingInviteePatch, MeetingOption,
    NewEventCalendars, RecurrenceChange, RepeatDraft, RepeatSummary, meeting_invitee_patch,
    repeat_change_of,
};
use time::{Duration, PrimitiveDateTime, Time};

use super::{
    date::{date_from_wall, now_wall, parse_wall, wall_string},
    drag::CreateSlot,
    editor_meeting::MeetingSelection,
};

/// A writable calendar offered by the create form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CalendarChoice {
    pub(super) account: String,
    pub(super) id: String,
    pub(super) label: String,
    pub(super) is_default: bool,
    /// The owning account's address: the organiser of a meeting created here.
    pub(super) address: String,
    /// Whether a meeting may be organised here: the core's `CalendarRow::can_invite`.
    pub(super) can_invite: bool,
    /// The video meetings an event here can have: the core's `CalendarRow::meeting_choices`.
    pub(super) meeting_choices: Vec<MeetingOption>,
    /// The one of them a new event here takes once it has an invitee: the core's
    /// `CalendarRow::default_meeting`.
    pub(super) default_meeting: Option<String>,
    /// Whether the account can be asked when people are busy: the core's
    /// `CalendarRow::can_check_availability`.
    pub(super) can_check_availability: bool,
    /// Whether the account lists the rooms it can book: `CalendarRow::can_list_rooms`.
    pub(super) can_list_rooms: bool,
}

/// The core's calendars for a new event as the create form lists them, each labelled with its
/// account's address only while the core names the accounts.
pub(super) fn new_event_choices(offered: NewEventCalendars) -> Vec<CalendarChoice> {
    let named = offered.named;
    offered
        .groups
        .into_iter()
        .flat_map(|group| group.calendars)
        .map(|calendar| CalendarChoice {
            label: if named {
                format!("{} · {}", calendar.account_address, calendar.name)
            } else {
                calendar.name.clone()
            },
            address: calendar.account_address,
            account: calendar.account,
            id: calendar.id,
            is_default: calendar.is_default,
            can_invite: calendar.can_invite,
            meeting_choices: calendar.meeting_choices,
            default_meeting: calendar.default_meeting,
            can_check_availability: calendar.can_check_availability,
            can_list_rooms: calendar.can_list_rooms,
        })
        .collect()
}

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
    /// The meeting the editor's Video meeting row opens showing.
    pub(super) editor_meeting: Option<EditorMeeting>,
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
            editor_meeting: detail.editor_meeting,
        }
    }
}

/// Values read from the GTK form when the user saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EventForm {
    pub(crate) title: String,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) all_day: bool,
    pub(crate) location: String,
    pub(crate) notes: String,
    pub(crate) calendar_index: u32,
    /// What the repeat controls hold, or `None` for "does not repeat". The `stored` rule it
    /// carries is what tells a rule that changed from one that did not, and what keeps the parts
    /// no control here models.
    pub(crate) repeat: Option<RepeatDraft>,
    /// The invitee list as it stands, organiser excluded. Read only where `can_invite` says the
    /// list was offered.
    pub(crate) invitees: Vec<MeetingInvitee>,
    /// What the Video meeting row holds.
    pub(crate) meeting: MeetingSelection,
    /// Whether the person picked in that row, None included.
    pub(crate) meeting_chosen: bool,
}

/// An open create/edit form. All validation and date-shape decisions stay outside GTK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EventEditor {
    pub(super) editing: Option<EventDetails>,
    pub(super) zone: String,
    pub(super) title: String,
    pub(super) start: String,
    pub(super) end: String,
    pub(super) all_day: bool,
    pub(super) location: String,
    pub(super) notes: String,
    pub(super) choices: Vec<CalendarChoice>,
    pub(super) selected: u32,
}

impl EventEditor {
    pub(super) fn create(choices: Vec<CalendarChoice>, zone: String) -> Self {
        Self::create_at(choices, zone, now_wall())
    }

    fn create_at(choices: Vec<CalendarChoice>, zone: String, now: PrimitiveDateTime) -> Self {
        let in_one_hour = now + Duration::hours(1);
        let start = in_one_hour.replace_minute(0).unwrap_or(in_one_hour);
        let start = start.replace_second(0).unwrap_or(start);
        let selected = default_index(&choices);
        Self {
            editing: None,
            zone,
            title: String::new(),
            start: wall_string(start),
            end: wall_string(start + Duration::hours(1)),
            all_day: false,
            location: String::new(),
            notes: String::new(),
            choices,
            selected,
        }
    }

    pub(super) fn create_slot(
        choices: Vec<CalendarChoice>,
        zone: String,
        slot: CreateSlot,
    ) -> Self {
        let midnight = PrimitiveDateTime::new(slot.date, Time::MIDNIGHT);
        let start = midnight + Duration::minutes(i64::from(slot.start_minutes));
        let end = midnight + Duration::minutes(i64::from(slot.end_minutes));
        let selected = default_index(&choices);
        Self {
            editing: None,
            zone,
            title: String::new(),
            start: wall_string(start),
            end: wall_string(end),
            all_day: false,
            location: String::new(),
            notes: String::new(),
            choices,
            selected,
        }
    }

    pub(super) fn edit(detail: EventDetails, choices: Vec<CalendarChoice>) -> Self {
        let selected = choices
            .iter()
            .position(|choice| choice.account == detail.account && choice.id == detail.calendar)
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(0);
        let end = if detail.all_day {
            date_from_wall(&detail.end)
                .and_then(time::Date::previous_day)
                .map_or_else(|| detail.end.clone(), |date| date.to_string())
        } else {
            detail.end.clone()
        };
        Self {
            zone: detail.timezone.clone(),
            title: detail.title.clone(),
            start: detail.start.clone(),
            end,
            all_day: detail.all_day,
            location: detail.location.clone().unwrap_or_default(),
            notes: detail.notes.clone().unwrap_or_default(),
            choices,
            selected,
            editing: Some(detail),
        }
    }

    pub(super) const fn can_edit_form(&self) -> bool {
        self.editing.is_none()
    }

    /// Whether this editor was opened on one occurrence of a series.
    pub(super) fn asks_about_the_series(&self) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|target| !target.occurrence.is_empty())
    }

    /// Whether the repeat controls are offered at all. An event that does not repeat can always
    /// be given a rule; one that already repeats can only be changed when the core handed over a
    /// draft, which it does not for a rule it could not state in full.
    pub(super) fn can_edit_repeat(&self) -> bool {
        self.editing
            .as_ref()
            .is_none_or(|target| !target.is_recurring || target.repeat_draft.is_some())
    }

    /// What a save of `form` should send for the repeat rule, or `None` to leave the series alone.
    ///
    /// The core decides it: a repeat changed and changed back is not a change, and the parts no
    /// control here models are put back by the same call.
    pub(super) fn repeat_change(&self, form: &EventForm) -> Option<RecurrenceChange> {
        if !self.can_edit_repeat() {
            return None;
        }
        let was_repeating = self
            .editing
            .as_ref()
            .is_some_and(|target| target.repeat_draft.is_some());
        repeat_change_of(form.repeat.clone(), was_repeating)
    }

    /// Whether this save has to ask *This event · All events* first.
    ///
    /// **A changed repeat, roster or meeting settles the question**, so it is not put: each
    /// belongs to the series, and one occurrence is an instance of a rule rather than a holder of
    /// one. The controls say so before the user touches them.
    pub(super) fn save_asks_about_the_series(&self, form: &EventForm) -> bool {
        self.asks_about_the_series()
            && self.repeat_change(form).is_none()
            && self.invitee_change(form).is_none()
            && self.meeting_change(form).is_none()
    }

    /// Whether the invitee controls are offered with the calendar at `index` picked: on a create,
    /// where its server sends invitations; on an edit, where this account organises the meeting.
    /// The account and calendar keys the core knows the calendar at `index` by.
    pub(super) fn calendar_keys(&self, index: u32) -> Option<(String, String)> {
        self.choice(index)
            .map(|choice| (choice.account.clone(), choice.id.clone()))
    }

    /// The addresses on a stored meeting that no invitee control edits: its organiser and any
    /// row whose role the editor cannot state.
    pub(super) fn unedited_addresses(&self) -> Vec<String> {
        self.editing
            .iter()
            .flat_map(|detail| &detail.attendees)
            .filter(|attendee| !attendee.is_organizer && attendee.role.is_none())
            .map(|attendee| attendee.email.clone())
            .collect()
    }

    pub(super) fn can_check_availability(&self, index: u32) -> bool {
        self.can_invite(index)
            && self
                .choice(index)
                .is_some_and(|choice| choice.can_check_availability)
    }

    pub(super) fn can_invite(&self, index: u32) -> bool {
        match &self.editing {
            Some(detail) => detail.can_edit_invitees,
            None => self.choice(index).is_some_and(|choice| choice.can_invite),
        }
    }

    /// Who organises the meeting, so the field can say that typing it adds nobody.
    pub(super) fn organiser(&self, index: u32) -> String {
        match &self.editing {
            Some(detail) => detail
                .attendees
                .iter()
                .find(|attendee| attendee.is_organizer)
                .map_or_default(|attendee| attendee.email.clone()),
            None => self
                .choice(index)
                .map_or_default(|choice| choice.address.clone()),
        }
    }

    /// The list the invitee controls open with: the rows of the meeting an organiser may edit.
    pub(super) fn initial_invitees(&self) -> Vec<MeetingInvitee> {
        self.editing
            .iter()
            .filter(|detail| detail.can_edit_invitees)
            .flat_map(|detail| &detail.attendees)
            .filter(|attendee| !attendee.is_organizer)
            .filter_map(|attendee| {
                Some(MeetingInvitee {
                    name: Some(attendee.name.clone()).filter(|name| !name.is_empty()),
                    email: attendee.email.clone(),
                    role: attendee.role?,
                    kind: attendee.is_room.then_some(MeetingInviteeKind::Room),
                })
            })
            .collect()
    }

    /// What a save of `form` changes about who is invited, or `None` to leave the roster alone.
    pub(super) fn invitee_change(&self, form: &EventForm) -> Option<MeetingInviteePatch> {
        let detail = self
            .editing
            .as_ref()
            .filter(|detail| detail.can_edit_invitees)?;
        meeting_invitee_patch(detail.attendees.clone(), form.invitees.clone())
    }

    fn choice(&self, index: u32) -> Option<&CalendarChoice> {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.choices.get(index))
    }

    /// The intent a Save dispatches.
    ///
    /// `this_occurrence_only` splits an override out of the series instead of rewriting it. Both
    /// edges always travel: an occurrence's own times are not the series', so a single-occurrence
    /// edit naming neither would move it onto the master's clock.
    pub(super) fn intent(
        &self,
        form: &EventForm,
        this_occurrence_only: bool,
    ) -> Result<Intent, &'static str> {
        let title = form.title.trim();
        if title.is_empty() {
            return Err("title");
        }
        let (start, end) = if form.all_day {
            let start = date_from_wall(form.start.trim()).ok_or("start")?;
            let end = date_from_wall(form.end.trim()).ok_or("end")?;
            if end < start {
                return Err("range");
            }
            let exclusive = end.next_day().ok_or("end")?;
            (start.to_string(), exclusive.to_string())
        } else {
            let start = parse_wall(form.start.trim()).ok_or("start")?;
            let end = parse_wall(form.end.trim()).ok_or("end")?;
            if end <= start {
                return Err("range");
            }
            (wall_string(start), wall_string(end))
        };
        let notes = optional_text(&form.notes);
        let location = optional_text(&form.location);
        if let Some(detail) = &self.editing {
            return Ok(Intent::Events {
                intent: EventIntent::Update {
                    account: detail.account.clone(),
                    key: detail.key.clone(),
                    title: Some(title.to_owned()),
                    start: Some(start),
                    end: Some(end),
                    notes: Some(notes.unwrap_or_default()),
                    location: Some(location.unwrap_or_default()),
                    occurrence: (this_occurrence_only && !detail.occurrence.is_empty())
                        .then(|| detail.occurrence.clone()),
                    // A rule belongs to the series, so it never travels with an occurrence. The
                    // save handler does not offer that combination, and this is
                    // the second place it cannot happen.
                    recurrence: (!this_occurrence_only)
                        .then(|| self.repeat_change(form))
                        .flatten(),
                    // The clocks above are this occurrence's, so a save meant for the series says
                    // where they came from and the core shifts the series by that much rather than
                    // moving its start onto this occurrence, which would delete every earlier one.
                    times_from_occurrence: (!this_occurrence_only && !detail.occurrence.is_empty())
                        .then(|| detail.occurrence.clone()),
                    // A roster belongs to the series, as a rule does.
                    invitees: (!this_occurrence_only)
                        .then(|| self.invitee_change(form))
                        .flatten(),
                    // So does a meeting, and the core refuses one sent with an occurrence.
                    meeting: (!this_occurrence_only)
                        .then(|| self.meeting_change(form))
                        .flatten(),
                },
            });
        }
        let choice = self.choice(form.calendar_index);
        Ok(Intent::Events {
            intent: EventIntent::Create {
                title: title.to_owned(),
                start,
                end,
                account: choice.map(|value| value.account.clone()),
                calendar: choice.map(|value| value.id.clone()),
                all_day: form.all_day,
                timezone: (!form.all_day && !self.zone.is_empty()).then(|| self.zone.clone()),
                notes,
                location,
                // A create sends the rule itself rather than one of the three answers an edit
                // gives.
                recurrence: match self.repeat_change(form) {
                    Some(RecurrenceChange::Set { rule }) => Some(rule),
                    Some(RecurrenceChange::Clear) | None => None,
                },
                invitees: (self.can_invite(form.calendar_index) && !form.invitees.is_empty())
                    .then(|| form.invitees.clone()),
                meeting: self.meeting_change(form),
            },
        })
    }
}

fn optional_text(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.to_owned())
}

fn default_index(choices: &[CalendarChoice]) -> u32 {
    choices
        .iter()
        .position(|choice| choice.is_default)
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "editor_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
#[path = "editor_invitees_tests.rs"]
mod invitees_tests;
