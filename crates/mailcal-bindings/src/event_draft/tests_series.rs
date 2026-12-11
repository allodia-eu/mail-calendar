//! An edit of a repeating meeting: what each scope offers and what its save carries.

use super::{
    DraftMeetingPick, EventDraftChange, EventDraftScope, change, edit_draft, event_draft_save,
    event_draft_view, person, words,
};
use crate::{EventIntent, Intent, MeetingChange, RecurrenceChange};

fn update_recurrence(draft: super::EventDraft) -> Option<RecurrenceChange> {
    let Some(Intent::Events {
        intent: EventIntent::Update { recurrence, .. },
    }) = event_draft_save(draft, words())
    else {
        panic!("an update");
    };
    recurrence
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
            pick: DraftMeetingPick::None,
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

#[test]
fn a_changed_rule_is_set_and_no_rule_stops_the_repeat() {
    let mut every_second = super::weekly();
    every_second.interval = 2;
    let set = change(
        edit_draft(EventDraftScope::Series),
        EventDraftChange::Repeat {
            repeat: Some(every_second),
        },
    );
    let Some(RecurrenceChange::Set { rule }) = update_recurrence(set) else {
        panic!("a changed rule is set");
    };
    assert_eq!(rule.interval, 2);

    let cleared = change(
        edit_draft(EventDraftScope::Series),
        EventDraftChange::Repeat { repeat: None },
    );
    assert_eq!(update_recurrence(cleared), Some(RecurrenceChange::Clear));
}

#[test]
fn a_rule_sent_to_one_occurrence_is_ignored() {
    let draft = change(
        edit_draft(EventDraftScope::Occurrence),
        EventDraftChange::Repeat { repeat: None },
    );
    assert_eq!(update_recurrence(draft), None);
}

#[test]
fn an_edit_keeps_the_events_form() {
    for scope in [EventDraftScope::Series, EventDraftScope::Occurrence] {
        let draft = edit_draft(scope);
        assert!(!event_draft_view(draft.clone()).offers_all_day);
        let turned = change(draft.clone(), EventDraftChange::AllDay { all_day: true });
        assert_eq!(turned, draft, "{scope:?}");
    }
}
