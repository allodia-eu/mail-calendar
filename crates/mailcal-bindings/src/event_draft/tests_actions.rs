//! The editor window's action bar and what its Delete removes.

use super::{
    EventDraft, EventDraftChange, EventDraftProblem, EventDraftScope, change, edit_draft,
    event_draft_view, slot, titled,
};
use crate::{
    EventDraftAction, EventDraftActionBlock, EventDraftActionItem, EventIntent, Intent,
    SchedulingNotOffered, event_draft_delete,
};

fn bar(draft: EventDraft) -> Vec<Vec<EventDraftActionItem>> {
    event_draft_view(draft)
        .actions
        .sections
        .into_iter()
        .map(|section| section.items)
        .collect()
}

fn actions(draft: EventDraft) -> Vec<Vec<EventDraftAction>> {
    bar(draft)
        .into_iter()
        .map(|items| items.into_iter().map(|item| item.action).collect())
        .collect()
}

fn deleted(draft: EventDraft) -> Option<(String, Option<String>)> {
    match event_draft_delete(draft)? {
        Intent::Events {
            intent: EventIntent::Delete {
                key, occurrence, ..
            },
        } => Some((key, occurrence)),
        _ => panic!("a delete"),
    }
}

#[test]
fn a_new_event_offers_save_and_discard_then_the_assistant() {
    use EventDraftAction::{Discard, Save, SchedulingAssistant};
    assert_eq!(
        actions(titled(slot(540, 600))),
        vec![vec![Save, Discard], vec![SchedulingAssistant]]
    );
}

#[test]
fn an_edit_adds_delete_and_one_occurrence_has_no_assistant() {
    use EventDraftAction::{Delete, Discard, Save, SchedulingAssistant};
    for scope in [EventDraftScope::Event, EventDraftScope::Series] {
        assert_eq!(
            actions(edit_draft(scope)),
            vec![vec![Save, Discard, Delete], vec![SchedulingAssistant]],
            "{scope:?}"
        );
    }
    // Who is invited belongs to the series, and the assistant edits it.
    assert_eq!(
        actions(edit_draft(EventDraftScope::Occurrence)),
        vec![vec![Save, Discard, Delete]]
    );
}

#[test]
fn save_waits_on_the_first_problem_and_discard_asks_only_after_a_change() {
    let untitled = bar(slot(540, 600));
    let save = &untitled[0][0];
    assert!(!save.enabled);
    assert_eq!(
        save.blocked,
        Some(EventDraftActionBlock::Problem {
            problem: EventDraftProblem::Title
        })
    );
    assert!(!untitled[0][1].confirm, "nothing typed, nothing to lose");

    let typed = bar(titled(slot(540, 600)));
    assert!(typed[0][0].enabled && typed[0][0].blocked.is_none());
    assert!(typed[0][1].confirm, "a title would be lost");
}

#[test]
fn delete_always_asks_first() {
    let items = bar(edit_draft(EventDraftScope::Event));
    let delete = &items[0][2];
    assert!(delete.enabled && delete.confirm);
}

#[test]
fn the_assistant_is_disabled_with_the_reason_where_availability_cannot_be_asked() {
    // The first calendar, "home", sends no invitations, so it offers no assistant at all.
    let home = change(
        titled(slot(540, 600)),
        EventDraftChange::Calendar { index: 0 },
    );
    assert_eq!(bar(home).len(), 1);
    let mut draft = titled(slot(540, 600));
    draft.calendars[1].can_check_availability = false;
    let assistant = &bar(draft)[1][0];
    assert!(!assistant.enabled);
    assert_eq!(
        assistant.blocked,
        Some(EventDraftActionBlock::Scheduling {
            reason: SchedulingNotOffered::ServerCannot
        })
    );
    let work = &bar(titled(slot(540, 600)))[1][0];
    assert!(work.enabled && work.blocked.is_none());
}

#[test]
fn delete_removes_what_the_window_edits() {
    assert_eq!(
        deleted(edit_draft(EventDraftScope::Occurrence)),
        Some(("evt".into(), Some("2026-12-10T09:00:00".into())))
    );
    assert_eq!(
        deleted(edit_draft(EventDraftScope::Series)),
        Some(("evt".into(), None))
    );
    assert_eq!(
        deleted(edit_draft(EventDraftScope::Event)),
        Some(("evt".into(), None))
    );
    assert_eq!(
        deleted(slot(540, 600)),
        None,
        "a new event has nothing to delete"
    );
}

#[test]
fn an_occurrence_that_names_none_deletes_nothing_rather_than_the_series() {
    let mut draft = edit_draft(EventDraftScope::Occurrence);
    if let Some(origin) = draft.origin.as_mut() {
        origin.occurrence.clear();
    }
    assert_eq!(deleted(draft), None);
}
