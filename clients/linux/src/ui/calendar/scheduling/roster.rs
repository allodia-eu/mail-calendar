//! Who the assistant adds to the meeting, and the words for each row. The list is the editor's own
//! (`Invitees`): the assistant edits it where the form does, and both draw it.

use mailcal_bindings::{
    InviteeCheck, MeetingInvitee, MeetingInviteeKind, MeetingInviteeRole, SchedulingGroup,
    SchedulingRoomsCoverage, SchedulingRoomsState, SchedulingRow, SchedulingRowState,
    SchedulingUnknownReason, check_meeting_invitee,
};

use super::super::invitees_editor::refusal;
use crate::l10n;

/// The heading of a group.
pub(super) fn group_title(group: SchedulingGroup) -> &'static str {
    match group {
        SchedulingGroup::Organiser => l10n::scheduling_group_organiser(),
        SchedulingGroup::Required => l10n::scheduling_group_required(),
        SchedulingGroup::Optional => l10n::scheduling_group_optional(),
        SchedulingGroup::Rooms => l10n::scheduling_group_rooms(),
    }
}

/// Why nothing is known about somebody, in words.
pub(super) fn reason_text(reason: SchedulingUnknownReason) -> &'static str {
    match reason {
        SchedulingUnknownReason::NotFound => l10n::scheduling_unknown_not_found(),
        SchedulingUnknownReason::NotPermitted => l10n::scheduling_unknown_not_permitted(),
        SchedulingUnknownReason::RangeTooLarge => l10n::scheduling_unknown_range_too_large(),
        SchedulingUnknownReason::NotAnswered => l10n::scheduling_unknown_not_answered(),
    }
}

/// The line under a row's name: what is being done or why nothing is known, else the address when
/// the name is not it.
pub(super) fn subtitle(row: &SchedulingRow) -> Option<String> {
    match &row.state {
        SchedulingRowState::Loading { .. } => Some(l10n::scheduling_loading().to_owned()),
        SchedulingRowState::Unknown { reason } => Some(reason_text(*reason).to_owned()),
        SchedulingRowState::Answered { .. } => row
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .map(|_| row.address.clone()),
    }
}

/// The name a row is drawn under.
pub(super) fn shown_name(row: &SchedulingRow) -> &str {
    row.name
        .as_deref()
        .filter(|name| !name.is_empty())
        .unwrap_or(&row.address)
}

/// What the group a person is added to makes of them.
fn role_and_kind(group: SchedulingGroup) -> (MeetingInviteeRole, Option<MeetingInviteeKind>) {
    match group {
        SchedulingGroup::Optional => (MeetingInviteeRole::Optional, None),
        SchedulingGroup::Rooms => (MeetingInviteeRole::Required, Some(MeetingInviteeKind::Room)),
        SchedulingGroup::Organiser | SchedulingGroup::Required => {
            (MeetingInviteeRole::Required, None)
        }
    }
}

/// Adds `typed` to `invitees` in `group`; the refusal in words when it cannot be. `others` are the
/// addresses on the meeting that no control here edits.
pub(super) fn admit(
    invitees: &mut Vec<MeetingInvitee>,
    typed: &str,
    name: Option<String>,
    group: SchedulingGroup,
    organiser: &str,
    others: &[String],
) -> Result<(), &'static str> {
    let invited = others
        .iter()
        .cloned()
        .chain(invitees.iter().map(|invitee| invitee.email.clone()))
        .collect();
    match check_meeting_invitee(typed.to_owned(), invited, organiser.to_owned()) {
        InviteeCheck::Valid { address } => {
            let (role, kind) = role_and_kind(group);
            invitees.push(MeetingInvitee {
                name,
                email: address,
                role,
                kind,
            });
            Ok(())
        }
        refused => Err(refusal(&refused).unwrap_or_default()),
    }
}

/// Takes `address` off the list.
pub(super) fn drop_address(invitees: &mut Vec<MeetingInvitee>, address: &str) {
    invitees.retain(|invitee| !invitee.email.eq_ignore_ascii_case(address));
}

/// Whether a row belongs on screen: the organiser's always, anybody else's while still invited.
pub(super) fn is_listed(row: &SchedulingRow, invitees: &[MeetingInvitee]) -> bool {
    row.group == SchedulingGroup::Organiser
        || invitees
            .iter()
            .any(|invitee| invitee.email.eq_ignore_ascii_case(&row.address))
}

/// What the Rooms add control says before its list: how complete the listing is, or what is
/// happening to it.
pub(super) fn rooms_note(
    state: SchedulingRoomsState,
    coverage: SchedulingRoomsCoverage,
) -> Option<&'static str> {
    match state {
        SchedulingRoomsState::NotAsked | SchedulingRoomsState::Loading => {
            Some(l10n::scheduling_rooms_loading())
        }
        SchedulingRoomsState::NotOffered => Some(l10n::scheduling_rooms_none()),
        SchedulingRoomsState::Failed => Some(l10n::scheduling_rooms_failed()),
        SchedulingRoomsState::Listed => match coverage {
            SchedulingRoomsCoverage::Complete => None,
            SchedulingRoomsCoverage::VisibleOnly => Some(l10n::scheduling_rooms_visible_only()),
            SchedulingRoomsCoverage::NotListed => Some(l10n::scheduling_rooms_not_listed()),
        },
    }
}

#[cfg(test)]
#[path = "roster_tests.rs"]
mod tests;
