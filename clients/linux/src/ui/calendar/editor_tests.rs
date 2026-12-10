//! A draft built by hand, and the editor over it, shared by every test of a control that edits
//! one. The rules the draft follows are the core's and are tested there
//! (`mailcal-bindings/src/event_draft/tests.rs`); these tests hold what the editor adds.

use std::{cell::Cell, rc::Rc};

use mailcal_bindings::{
    CalendarColor, CalendarRow, DraftMeetingPick, EditorMeeting, EventAttendee, EventDraft,
    EventDraftChange, EventDraftOrigin, EventDraftScope, EventDraftValues, MeetingInvitee,
    MeetingInviteeRole, MeetingOption, RecurrenceDay, RecurrenceEnd, RecurrenceFrequency,
    RecurrenceWeekday, RepeatDraft, ResponseStatus, SimpleRecurrence, Swatch,
};

use super::EventEditor;

fn swatch() -> Swatch {
    Swatch {
        background: "#000000".to_owned(),
        text: "#ffffff".to_owned(),
        border: "#000000".to_owned(),
    }
}

/// A calendar the picker lists. `work` is the default one.
pub(in crate::ui::calendar) fn calendar(id: &str, can_invite: bool) -> CalendarRow {
    CalendarRow {
        account: "account-a".to_owned(),
        account_address: "me@test.local".to_owned(),
        id: id.to_owned(),
        name: id.to_owned(),
        color: CalendarColor {
            hex: "#3366ff".to_owned(),
            light: swatch(),
            dark: swatch(),
        },
        visible: true,
        can_write: true,
        can_invite,
        can_check_availability: can_invite,
        can_list_rooms: false,
        meeting_choices: Vec::new(),
        default_meeting: None,
        is_default: id == "work",
    }
}

pub(in crate::ui::calendar) fn meeting_option(id: &str, name: &str) -> MeetingOption {
    MeetingOption {
        id: id.to_owned(),
        name: name.to_owned(),
        through: None,
    }
}

fn values(calendar: u32) -> EventDraftValues {
    EventDraftValues {
        calendar,
        title: String::new(),
        all_day: false,
        start_date: "2026-12-10".to_owned(),
        start_minutes: 10 * 60,
        end_date: "2026-12-10".to_owned(),
        end_minutes: 11 * 60,
        location: String::new(),
        notes: String::new(),
        repeat: None,
        invitees: Vec::new(),
        meeting: DraftMeetingPick::None,
        meeting_chosen: false,
    }
}

/// A new event on 10 December from ten to eleven, on the default calendar of `calendars`.
pub(in crate::ui::calendar) fn new_draft(calendars: Vec<CalendarRow>) -> EventDraft {
    let selected = calendars
        .iter()
        .position(|calendar| calendar.is_default)
        .unwrap_or(0);
    let values = values(u32::try_from(selected).unwrap());
    EventDraft {
        scope: EventDraftScope::New,
        origin: None,
        named: calendars.len() > 1,
        calendars,
        zone: "Europe/Amsterdam".to_owned(),
        opened: values.clone(),
        values,
    }
}

/// A new event on a calendar that sends invitations, and one that does not.
pub(in crate::ui::calendar) fn new_editor() -> EventEditor {
    EventEditor::new(new_draft(vec![
        calendar("home", false),
        calendar("work", true),
    ]))
}

pub(in crate::ui::calendar) fn invitee(email: &str) -> MeetingInvitee {
    MeetingInvitee {
        name: None,
        email: email.to_owned(),
        role: MeetingInviteeRole::Required,
        kind: None,
    }
}

fn attendee(email: &str, is_organizer: bool) -> EventAttendee {
    EventAttendee {
        name: String::new(),
        email: email.to_owned(),
        is_organizer,
        role: (!is_organizer).then_some(MeetingInviteeRole::Required),
        response: ResponseStatus::NeedsAction,
        is_room: false,
    }
}

/// A weekly rule as the core seeds the repeat controls from a stored one.
pub(in crate::ui::calendar) fn weekly() -> RepeatDraft {
    RepeatDraft {
        frequency: RecurrenceFrequency::Weekly,
        interval: 1,
        weekdays: vec![RecurrenceWeekday::Thursday],
        end: RecurrenceEnd::Never,
        stored: Some(SimpleRecurrence {
            frequency: RecurrenceFrequency::Weekly,
            interval: 1,
            days: vec![RecurrenceDay {
                day: RecurrenceWeekday::Thursday,
                nth: None,
            }],
            month_days: Vec::new(),
            months: Vec::new(),
            end: RecurrenceEnd::Never,
        }),
    }
}

/// An edit of a meeting this account organises, opened on its 10 December occurrence, for `scope`.
/// `Event` is the same meeting without a rule; the other scopes open the weekly series.
pub(in crate::ui::calendar) fn edit_draft(scope: EventDraftScope) -> EventDraft {
    let repeating = !matches!(scope, EventDraftScope::Event | EventDraftScope::New);
    let mut values = values(0);
    values.title = "Standup".to_owned();
    values.start_minutes = 9 * 60;
    values.end_minutes = 9 * 60 + 30;
    values.invitees = vec![invitee("ann@test.local")];
    values.repeat = repeating.then(weekly);
    EventDraft {
        scope,
        origin: Some(EventDraftOrigin {
            account: "account-a".to_owned(),
            key: "event-a".to_owned(),
            occurrence: if scope == EventDraftScope::Occurrence {
                "2026-12-10T09:00:00".to_owned()
            } else {
                String::new()
            },
            attendees: vec![
                attendee("me@test.local", true),
                attendee("ann@test.local", false),
            ],
            can_edit_invitees: scope != EventDraftScope::Occurrence,
            editor_meeting: None::<EditorMeeting>,
            is_recurring: repeating,
            was_repeating: repeating,
            repeat_summary: None,
        }),
        calendars: vec![calendar("work", true)],
        named: false,
        zone: "Europe/Amsterdam".to_owned(),
        opened: values.clone(),
        values,
    }
}

pub(in crate::ui::calendar) fn edit_editor(scope: EventDraftScope) -> EventEditor {
    EventEditor::new(edit_draft(scope))
}

#[test]
fn a_follower_hears_the_view_at_once_and_after_every_change() {
    let editor = new_editor();
    let titles: Rc<std::cell::RefCell<Vec<String>>> = Rc::default();
    let seen = Rc::clone(&titles);
    editor.follow(move |view| seen.borrow_mut().push(view.title.clone()));
    assert_eq!(*titles.borrow(), [""]);

    editor.apply(EventDraftChange::Title {
        title: "Planning".to_owned(),
    });
    assert_eq!(*titles.borrow(), ["", "Planning"]);
    assert_eq!(editor.draft().values.title, "Planning");
}

#[test]
fn a_clone_shares_the_draft_and_its_followers() {
    let editor = new_editor();
    let heard = Rc::new(Cell::new(0));
    let counter = Rc::clone(&heard);
    editor.follow(move |_| counter.set(counter.get() + 1));
    editor.clone().apply(EventDraftChange::Location {
        location: "Room".to_owned(),
    });
    assert_eq!(heard.get(), 2);
    assert_eq!(editor.draft().values.location, "Room");
}

#[test]
fn the_editor_reads_the_scope_and_the_stored_event_from_the_draft() {
    assert!(!new_editor().is_edit());
    assert_eq!(new_editor().scope(), EventDraftScope::New);
    let series = edit_editor(EventDraftScope::Series);
    assert!(series.is_edit());
    assert_eq!(series.scope(), EventDraftScope::Series);
    assert_eq!(series.repeat(), Some(weekly()));
    assert_eq!(series.organiser(), series.view().organiser);
    assert_eq!(series.unedited_addresses(), Vec::<String>::new());
}

#[test]
fn an_edit_remembers_the_stored_span_so_its_own_busy_time_is_not_a_clash() {
    assert_eq!(new_editor().original_span(), None);
    assert_eq!(
        edit_editor(EventDraftScope::Series).original_span(),
        Some((
            "2026-12-10T09:00:00".to_owned(),
            "2026-12-10T09:30:00".to_owned()
        ))
    );
}

#[test]
fn only_a_calendar_that_sends_invitations_offers_the_roster() {
    let editor = new_editor();
    assert!(editor.can_invite());
    editor.apply(EventDraftChange::Calendar { index: 0 });
    assert!(!editor.can_invite());
    assert!(!editor.can_check_availability());
    assert!(!edit_editor(EventDraftScope::Occurrence).can_invite());
}
