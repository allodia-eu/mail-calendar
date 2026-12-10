//! The draft's rules, driven as a client drives them: open, change, view, save.

use super::{
    EventDraft, EventDraftAt, EventDraftChange, EventDraftOrigin, EventDraftProblem,
    EventDraftScope, EventDraftValues, MeetingPick, app::new_values, event_draft_change,
    event_draft_save, event_draft_view,
};
use crate::{
    CalendarColor, CalendarRow, EditorMeeting, EventAttendee, EventIntent, Intent, MeetingChange,
    MeetingInvitee, MeetingInviteeRole, MeetingOption, MeetingWords, RecurrenceEnd,
    RecurrenceFrequency, RepeatDraft, Swatch, records_invitation::ResponseStatus,
};

fn swatch() -> Swatch {
    Swatch {
        background: "#000000".into(),
        text: "#ffffff".into(),
        border: "#000000".into(),
    }
}

fn calendar(id: &str, can_invite: bool) -> CalendarRow {
    CalendarRow {
        account: "acc".into(),
        account_address: "me@test.local".into(),
        id: id.into(),
        name: id.into(),
        color: CalendarColor {
            hex: "#3366ff".into(),
            light: swatch(),
            dark: swatch(),
        },
        visible: true,
        can_write: true,
        can_invite,
        can_check_availability: can_invite,
        can_list_rooms: false,
        meeting_choices: vec![MeetingOption {
            id: "jitsi".into(),
            name: "Jitsi Meet".into(),
            through: None,
        }],
        default_meeting: can_invite.then(|| "jitsi".to_owned()),
        is_default: id == "work",
    }
}

fn new_draft(at: EventDraftAt) -> EventDraft {
    let calendars = vec![calendar("home", false), calendar("work", true)];
    let values = new_values(at, 1).unwrap();
    EventDraft {
        scope: EventDraftScope::New,
        origin: None,
        calendars,
        named: false,
        zone: "Europe/Amsterdam".into(),
        opened: values.clone(),
        values,
    }
}

fn slot(start: u32, end: u32) -> EventDraft {
    new_draft(EventDraftAt::Slot {
        date: "2026-12-10".into(),
        start_minutes: start,
        end_minutes: end,
    })
}

fn change(draft: EventDraft, change: EventDraftChange) -> EventDraft {
    event_draft_change(draft, change)
}

fn titled(draft: EventDraft) -> EventDraft {
    change(
        draft,
        EventDraftChange::Title {
            title: "Standup".into(),
        },
    )
}

fn words() -> MeetingWords {
    MeetingWords {
        meeting: "Video meeting".into(),
        join: "Join".into(),
        meeting_id: "Meeting ID".into(),
        passcode: "Passcode".into(),
        dial_in: "Dial in".into(),
        dial_in_code: "Conference ID".into(),
    }
}

fn person(email: &str) -> MeetingInvitee {
    MeetingInvitee {
        name: None,
        email: email.into(),
        role: MeetingInviteeRole::Required,
        kind: None,
    }
}

fn attendee(email: &str, organiser: bool) -> EventAttendee {
    EventAttendee {
        name: String::new(),
        email: email.into(),
        is_organizer: organiser,
        role: (!organiser).then_some(MeetingInviteeRole::Required),
        response: ResponseStatus::NeedsAction,
        is_room: false,
    }
}

/// An edit of a repeating meeting this account organises, opened on its 10 December occurrence.
fn edit_draft(scope: EventDraftScope) -> EventDraft {
    let values = EventDraftValues {
        calendar: 0,
        title: "Standup".into(),
        invitees: vec![person("ann@test.local")],
        meeting: MeetingPick::Choice { id: "jitsi".into() },
        repeat: Some(weekly()),
        ..new_values(
            EventDraftAt::Slot {
                date: "2026-12-10".into(),
                start_minutes: 9 * 60,
                end_minutes: 9 * 60 + 30,
            },
            0,
        )
        .unwrap()
    };
    EventDraft {
        scope,
        origin: Some(EventDraftOrigin {
            account: "acc".into(),
            key: "evt".into(),
            occurrence: "2026-12-10T09:00:00".into(),
            attendees: vec![
                attendee("me@test.local", true),
                attendee("ann@test.local", false),
            ],
            can_edit_invitees: true,
            editor_meeting: Some(EditorMeeting {
                name: Some("Jitsi Meet".into()),
                choice: Some("jitsi".into()),
            }),
            is_recurring: true,
            was_repeating: true,
        }),
        calendars: vec![calendar("work", true)],
        named: true,
        zone: "Europe/Amsterdam".into(),
        opened: values.clone(),
        values,
    }
}

fn weekly() -> RepeatDraft {
    RepeatDraft {
        frequency: RecurrenceFrequency::Weekly,
        interval: 1,
        weekdays: vec![crate::RecurrenceWeekday::Thursday],
        end: RecurrenceEnd::Never,
        // As the core seeds it from the stored rule, so leaving it alone is not a change.
        stored: Some(crate::SimpleRecurrence {
            frequency: RecurrenceFrequency::Weekly,
            interval: 1,
            days: vec![crate::RecurrenceDay {
                day: crate::RecurrenceWeekday::Thursday,
                nth: None,
            }],
            month_days: Vec::new(),
            months: Vec::new(),
            end: RecurrenceEnd::Never,
        }),
    }
}

fn create(draft: EventDraft) -> EventIntent {
    let Some(Intent::Events { intent }) = event_draft_save(draft, words()) else {
        panic!("expected an event intent");
    };
    intent
}

#[test]
fn the_new_event_button_starts_at_the_next_whole_hour_for_an_hour() {
    let draft = new_draft(EventDraftAt::Now {
        date: "2026-12-10".into(),
        minutes: 14 * 60 + 5,
    });
    let view = event_draft_view(draft);
    assert_eq!((view.start_minutes, view.end_minutes), (15 * 60, 16 * 60));
    assert!(!view.all_day);
    // Late in the evening the next hour is tomorrow.
    let late = event_draft_view(new_draft(EventDraftAt::Now {
        date: "2026-12-10".into(),
        minutes: 23 * 60 + 30,
    }));
    assert_eq!(
        (late.start_date.as_str(), late.start_minutes),
        ("2026-12-11", 0)
    );
}

#[test]
fn a_drawn_slot_opens_on_the_time_drawn_and_midnight_is_not_another_day() {
    let view = event_draft_view(slot(22 * 60, 24 * 60));
    assert_eq!((view.start_minutes, view.end_minutes), (22 * 60, 0));
    assert_eq!(view.end_date, "2026-12-11");
    assert!(!view.spans_days);
    assert_eq!(view.calendar.unwrap().id, "work", "the default calendar");
}

#[test]
fn moving_the_start_keeps_the_length_and_crosses_midnight() {
    let draft = change(
        slot(19 * 60 + 15, 21 * 60 + 45),
        EventDraftChange::StartTime { minutes: 23 * 60 },
    );
    let view = event_draft_view(draft.clone());
    assert_eq!(view.end_date, "2026-12-11");
    assert_eq!(view.end_minutes, 60 + 30);
    let moved = event_draft_view(change(
        draft,
        EventDraftChange::StartDate {
            date: "2026-12-14".into(),
        },
    ));
    assert_eq!(
        (moved.start_date.as_str(), moved.end_date.as_str()),
        ("2026-12-14", "2026-12-15")
    );
}

#[test]
fn the_end_dropdown_counts_from_the_start_and_names_its_own_entry() {
    let view = event_draft_view(slot(19 * 60 + 15, 21 * 60 + 45));
    let first = &view.end_choices[0];
    assert_eq!(
        (first.minutes, first.duration_minutes),
        (19 * 60 + 45, Some(30))
    );
    let picked = &view.end_choices[view.end_choice.unwrap() as usize];
    assert_eq!(picked.duration_minutes, Some(150));
    // A length off the half hour is listed too, in its place.
    let odd = event_draft_view(slot(10 * 60, 10 * 60 + 45));
    let picked = &odd.end_choices[odd.end_choice.unwrap() as usize];
    assert_eq!(
        (picked.minutes, picked.duration_minutes),
        (10 * 60 + 45, Some(45))
    );
    // Picking one sets the end that far after the start.
    let longer = change(
        slot(10 * 60, 11 * 60),
        EventDraftChange::EndAfter { minutes: 120 },
    );
    assert_eq!(event_draft_view(longer).end_minutes, 12 * 60);
}

#[test]
fn the_start_dropdown_holds_a_start_off_the_half_hour() {
    let view = event_draft_view(slot(19 * 60 + 15, 20 * 60));
    assert!(
        view.start_choices
            .iter()
            .any(|choice| choice.minutes == 19 * 60 + 15)
    );
    assert_eq!(view.start_choices.len(), 49);
}

#[test]
fn all_day_keeps_the_days_and_gives_the_times_back() {
    let draft = change(
        slot(23 * 60, 24 * 60),
        EventDraftChange::AllDay { all_day: true },
    );
    let view = event_draft_view(draft.clone());
    assert_eq!(
        (view.start_date.as_str(), view.end_date.as_str()),
        ("2026-12-10", "2026-12-10")
    );
    let back = event_draft_view(change(draft, EventDraftChange::AllDay { all_day: false }));
    assert_eq!((back.start_minutes, back.end_minutes), (23 * 60, 0));
    assert_eq!(back.end_date, "2026-12-11");
}

#[test]
fn an_all_day_event_is_saved_with_the_day_after_its_last() {
    let draft = titled(new_draft(EventDraftAt::Day {
        date: "2026-12-10".into(),
    }));
    let EventIntent::Create {
        start,
        end,
        all_day,
        timezone,
        ..
    } = create(draft)
    else {
        panic!("a create");
    };
    assert_eq!((start.as_str(), end.as_str()), ("2026-12-10", "2026-12-11"));
    assert!(all_day);
    assert_eq!(timezone, None);
}

#[test]
fn save_waits_for_a_title_and_an_end_after_the_start() {
    let draft = slot(10 * 60, 11 * 60);
    assert_eq!(
        event_draft_view(draft.clone()).problems,
        vec![EventDraftProblem::Title]
    );
    assert!(event_draft_save(draft.clone(), words()).is_none());
    let backwards = change(titled(draft), EventDraftChange::EndTime { minutes: 9 * 60 });
    assert_eq!(
        event_draft_view(backwards.clone()).problems,
        vec![EventDraftProblem::Range]
    );
    assert!(event_draft_save(backwards, words()).is_none());
}

#[test]
fn a_draft_changed_and_changed_back_has_nothing_to_discard() {
    let draft = slot(10 * 60, 11 * 60);
    assert!(!event_draft_view(draft.clone()).changed);
    let typed = titled(draft);
    assert!(event_draft_view(typed.clone()).changed);
    let cleared = change(
        typed,
        EventDraftChange::Title {
            title: String::new(),
        },
    );
    assert!(!event_draft_view(cleared).changed);
}

#[test]
fn a_create_sends_the_wall_clock_in_the_zone_and_blank_text_as_nothing() {
    let draft = change(
        titled(slot(19 * 60 + 15, 21 * 60 + 45)),
        EventDraftChange::Notes { notes: "  ".into() },
    );
    let EventIntent::Create {
        start,
        end,
        account,
        calendar,
        timezone,
        notes,
        invitees,
        meeting,
        ..
    } = create(draft)
    else {
        panic!("a create");
    };
    assert_eq!(start, "2026-12-10T19:15:00");
    assert_eq!(end, "2026-12-10T21:45:00");
    assert_eq!(
        (account.as_deref(), calendar.as_deref()),
        (Some("acc"), Some("work"))
    );
    assert_eq!(timezone.as_deref(), Some("Europe/Amsterdam"));
    assert_eq!((notes, invitees, meeting), (None, None, None));
}

#[test]
fn inviting_someone_brings_the_calendars_meeting_until_one_is_picked() {
    let invited = change(
        titled(slot(600, 660)),
        EventDraftChange::Invitees {
            invitees: vec![person("ann@test.local")],
        },
    );
    let row = event_draft_view(invited.clone()).meeting.unwrap();
    assert!(row.announces);
    assert_eq!(
        row.options[row.selected as usize].pick,
        MeetingPick::Choice { id: "jitsi".into() }
    );
    let EventIntent::Create {
        invitees, meeting, ..
    } = create(invited.clone())
    else {
        panic!("a create");
    };
    assert_eq!(invitees.unwrap().len(), 1);
    assert!(matches!(meeting, Some(MeetingChange::Set { ref choice, .. }) if choice == "jitsi"));
    // Picking None is kept.
    let none = change(
        invited,
        EventDraftChange::Meeting {
            pick: MeetingPick::None,
        },
    );
    let EventIntent::Create { meeting, .. } = create(none) else {
        panic!("a create");
    };
    assert_eq!(meeting, None);
}

#[test]
fn a_calendar_that_sends_no_invitations_offers_no_invitees() {
    let home = change(slot(600, 660), EventDraftChange::Calendar { index: 0 });
    let view = event_draft_view(home.clone());
    assert!(!view.offers_invitees);
    assert_eq!(view.organiser, "me@test.local");
    let ignored = change(
        home,
        EventDraftChange::Invitees {
            invitees: vec![person("ann@test.local")],
        },
    );
    assert!(ignored.values.invitees.is_empty());
}

#[test]
fn one_occurrence_offers_no_rule_roster_or_meeting_and_splits_out() {
    let draft = edit_draft(EventDraftScope::Occurrence);
    let view = event_draft_view(draft.clone());
    assert!(!view.offers_repeat && !view.offers_invitees && view.meeting.is_none());
    assert!(!view.can_change_calendar);
    let moved = change(draft, EventDraftChange::StartTime { minutes: 10 * 60 });
    let Some(Intent::Events {
        intent:
            EventIntent::Update {
                occurrence,
                times_from_occurrence,
                recurrence,
                invitees,
                meeting,
                start,
                ..
            },
    }) = event_draft_save(moved, words())
    else {
        panic!("an update");
    };
    assert_eq!(occurrence.as_deref(), Some("2026-12-10T09:00:00"));
    assert_eq!(times_from_occurrence, None);
    assert_eq!((recurrence, invitees, meeting), (None, None, None));
    assert_eq!(start.as_deref(), Some("2026-12-10T10:00:00"));
}

#[test]
fn a_series_edit_says_where_its_clocks_were_read_and_carries_the_roster() {
    let draft = change(
        edit_draft(EventDraftScope::Series),
        EventDraftChange::Invitees {
            invitees: vec![person("ann@test.local"), person("bob@test.local")],
        },
    );
    let view = event_draft_view(draft.clone());
    assert!(view.offers_repeat && view.offers_invitees);
    assert_eq!(view.organiser, "me@test.local");
    let Some(Intent::Events {
        intent:
            EventIntent::Update {
                occurrence,
                times_from_occurrence,
                invitees,
                meeting,
                recurrence,
                ..
            },
    }) = event_draft_save(draft, words())
    else {
        panic!("an update");
    };
    assert_eq!(occurrence, None);
    assert_eq!(
        times_from_occurrence.as_deref(),
        Some("2026-12-10T09:00:00")
    );
    assert_eq!(invitees.unwrap().upsert.len(), 1);
    assert_eq!((meeting, recurrence), (None, None), "nothing else changed");
}

#[test]
fn taking_the_meeting_off_an_event_removes_it() {
    let draft = change(
        edit_draft(EventDraftScope::Series),
        EventDraftChange::Meeting {
            pick: MeetingPick::None,
        },
    );
    let Some(Intent::Events {
        intent: EventIntent::Update { meeting, .. },
    }) = event_draft_save(draft, words())
    else {
        panic!("an update");
    };
    assert_eq!(meeting, Some(MeetingChange::Remove));
}

#[test]
fn an_edit_never_moves_to_another_calendar() {
    let draft = change(
        edit_draft(EventDraftScope::Event),
        EventDraftChange::Calendar { index: 3 },
    );
    assert_eq!(draft.values.calendar, 0);
}

#[path = "tests_app.rs"]
mod with_app;
