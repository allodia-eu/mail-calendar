//! The editor window's action bar (`docs/event-editor.md`, section 2): which actions it carries, in
//! which order, which respond, and what Delete removes.

use super::{EventDraft, EventDraftProblem, EventDraftScope};
use crate::{EventIntent, Intent, SchedulingNotOffered};

/// What a bar item does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EventDraftAction {
    /// Write the draft: [`event_draft_save`](crate::event_draft_save).
    Save,
    /// Close without writing.
    Discard,
    /// Remove what the window edits, in its scope: [`event_draft_delete`].
    Delete,
    /// Open the scheduling assistant over the draft.
    SchedulingAssistant,
}

/// Why an item does not respond; the client words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum EventDraftActionBlock {
    /// Save waits on the draft: the first of `EventDraftView::problems`.
    Problem {
        /// What is wrong.
        problem: EventDraftProblem,
    },
    /// The calendar's account cannot be asked when people are busy.
    Scheduling {
        /// Why, as the assistant itself would say it.
        reason: SchedulingNotOffered,
    },
}

/// One item of the bar.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftActionItem {
    /// What it does.
    pub action: EventDraftAction,
    /// Whether it responds; a disabled item keeps its place.
    pub enabled: bool,
    /// Why it does not respond; `None` while it does.
    pub blocked: Option<EventDraftActionBlock>,
    /// Whether a client asks before acting: Delete always, Discard when it would lose a change.
    pub confirm: bool,
}

/// One group of the bar: the items between two dividers.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftActionSection {
    /// The items, in order; never empty.
    pub items: Vec<EventDraftActionItem>,
}

/// The editor window's action bar. A client draws the sections in order with a divider between
/// them, adds no item, removes none and enables none; items leave from the end into a ⋯ menu when
/// the row is too narrow, as the mail command bar's do (`docs/command-bar.md`, rule 4).
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct EventDraftActionBar {
    /// The groups, in order.
    pub sections: Vec<EventDraftActionSection>,
}

impl EventDraft {
    /// Save, Discard, and Delete on an edit; then, past a divider, the scheduling assistant
    /// wherever the draft offers invitees, since it edits who is invited in place.
    pub(super) fn action_bar(
        &self,
        problems: &[EventDraftProblem],
        changed: bool,
        can_check_availability: bool,
    ) -> EventDraftActionBar {
        let mut writes = vec![
            EventDraftActionItem {
                action: EventDraftAction::Save,
                enabled: problems.is_empty(),
                blocked: problems
                    .first()
                    .map(|&problem| EventDraftActionBlock::Problem { problem }),
                confirm: false,
            },
            EventDraftActionItem {
                action: EventDraftAction::Discard,
                enabled: true,
                blocked: None,
                confirm: changed,
            },
        ];
        // An edit opens only where the account may write the event (`event_draft_edit`).
        if self.origin.is_some() {
            writes.push(EventDraftActionItem {
                action: EventDraftAction::Delete,
                enabled: true,
                blocked: None,
                confirm: true,
            });
        }
        let mut sections = vec![EventDraftActionSection { items: writes }];
        if self.offers_invitees() {
            sections.push(EventDraftActionSection {
                items: vec![EventDraftActionItem {
                    action: EventDraftAction::SchedulingAssistant,
                    enabled: can_check_availability,
                    blocked: (!can_check_availability).then_some(
                        EventDraftActionBlock::Scheduling {
                            reason: SchedulingNotOffered::ServerCannot,
                        },
                    ),
                    confirm: false,
                }],
            });
        }
        EventDraftActionBar { sections }
    }
}

/// The intent the bar's Delete dispatches once confirmed, or `None` for a new event. It removes
/// what the window edits: the occurrence on [`EventDraftScope::Occurrence`], every event of the
/// series on [`EventDraftScope::Series`], the event otherwise. The scope was chosen at Edit, so
/// nothing more is asked than the confirmation.
#[must_use]
#[uniffi::export]
pub fn event_draft_delete(draft: EventDraft) -> Option<Intent> {
    let origin = draft.origin?;
    let occurrence = match draft.scope {
        // An occurrence that names none would delete the whole series instead.
        EventDraftScope::Occurrence if origin.occurrence.is_empty() => return None,
        EventDraftScope::Occurrence => Some(origin.occurrence),
        EventDraftScope::New | EventDraftScope::Event | EventDraftScope::Series => None,
    };
    Some(Intent::Events {
        intent: EventIntent::Delete {
            account: origin.account,
            key: origin.key,
            occurrence,
        },
    })
}
