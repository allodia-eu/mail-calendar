//! What the event editor tells the scheduling assistant about its calendar and invitees.

use super::editor::EventEditor;

impl EventEditor {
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
}
