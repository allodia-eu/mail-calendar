// What the invitee list and the scheduling assistant need from an editor: the phone's sheet holds
// an `EventEditorState`, a Mac's flyout and window an `EventDraftEditor` over the core's draft.

import MailcalBindings

protocol EventPeopleEditor {
    /// Who is invited, as the controls hold it.
    var roster: InviteeRoster { get set }
    /// Who organises the meeting, so typing that address adds nobody.
    var organiser: String { get }
    /// Whether the roster may be changed here.
    var canInvite: Bool { get }
    /// Whether this is a new event, which says why nobody can be invited where nobody can.
    var isNewEvent: Bool { get }
    /// Everyone on the stored event, organiser first; none on a new one.
    var storedAttendees: [EventAttendee] { get }
    /// What the scheduling assistant draws and sends to the core.
    var schedulingFields: SchedulingFields { get }
    /// What opens the assistant, or `nil` where no meeting can be organised.
    var schedulingOpen: SchedulingIntent? { get }
    /// Applies one change the assistant made.
    mutating func apply(_ edit: SchedulingEdit)
}

extension EventPeopleEditor {
    /// The invitee field changed; see `InviteeRoster.fieldChanged`.
    mutating func inviteeFieldChanged(_ value: String) {
        roster.fieldChanged(value, organiser: organiser)
    }

    /// Adds the address still being typed; `false` when it cannot be invited. Save calls this
    /// first, so an address typed and not added is not lost, and a refused one stops the save.
    mutating func takeTypedInvitee() -> Bool {
        roster.takeTyped(organiser: organiser)
    }

    /// The rows of the stored event no control here may change, as the assistant invites them.
    var fixedInvitees: [MeetingInvitee] {
        storedAttendees
            .filter { !$0.isOrganizer && $0.role == nil }
            .map { attendee in
                MeetingInvitee(
                    name: attendee.name.isEmpty ? nil : attendee.name, email: attendee.email,
                    role: .required, kind: attendee.isRoom ? .room : nil
                )
            }
    }

    /// The roster half of a change the assistant made.
    mutating func applyToRoster(_ edit: SchedulingEdit) {
        switch edit {
        case .invite(let invitee):
            _ = roster.invite(invitee, organiser: organiser)
        case .remove(let email):
            if let index = roster.index(of: email), !roster.keepsLastInvitee {
                roster.remove(at: index)
            }
        case .optional(let email, let optional):
            if let index = roster.index(of: email) { roster.setOptional(optional, at: index) }
        case .times, .allDay:
            break
        }
    }
}

extension EventEditorState: EventPeopleEditor {
    var isNewEvent: Bool { editing == nil }
    var storedAttendees: [EventAttendee] { editing?.attendees ?? [] }
}
