// What the scheduling assistant reads from the event editor and what it changes there
// (docs/scheduling-assistant.md). The assistant edits the editor's own state, so a time dragged in
// the assistant is the time Save sends. On a Mac the assistant's window asks the editor through the
// model; on an iPad and an iPhone it writes the editor directly. Both go through `apply`.

import Foundation
import MailcalBindings

/// The part of the editor the assistant draws and sends to the core.
struct SchedulingFields: Equatable {
    /// The wall clock, as the editor holds it; see `EventEditorState`.
    var start: Date
    /// For an all-day event, the last day, inclusive, as the editor shows it.
    var end: Date
    var allDay: Bool
    /// The zone the wall clocks are in.
    var zone: String
    /// The rows no control here may change (a chair, a role the editor cannot state).
    var fixed: [MeetingInvitee]
    /// The rows the organiser edits, in the editor's order.
    var invitees: [MeetingInvitee]
    var organiser: String
    /// Whether all day may be switched: only on a create.
    var canEditAllDay: Bool
    /// Whether the one invitee left must stay (`InviteeRoster.keepsLastInvitee`).
    var keepsLastInvitee: Bool

    /// Whether `address` is a row the organiser edits here.
    func editable(_ address: String) -> MeetingInvitee? {
        invitees.first { $0.email.caseInsensitiveCompare(address) == .orderedSame }
    }

    /// Everybody already on the meeting, for the core's check of a new address.
    var invited: [String] { (fixed + invitees).map(\.email) }

    /// What the core is told the editor holds.
    var update: SchedulingIntent {
        .update(
            start: allDay ? EventEditorState.dateOnly(start) : EventEditorState.wallClock(start),
            // The editor's all-day end is inclusive; the core's is the exclusive next day.
            end: allDay
                ? EventEditorState.dateOnly(EventEditorState.nextDay(end))
                : EventEditorState.wallClock(end),
            allDay: allDay,
            people: fixed + invitees
        )
    }

    /// The first day the event touches, `YYYY-MM-DD`.
    var firstDay: String { EventEditorState.dateOnly(start) }

    /// How long the event lasts, in minutes; what a drag or a new start keeps.
    var minutes: Int { max(Int(end.timeIntervalSince(start) / 60), 0) }
}

/// One change the assistant makes to the editor.
enum SchedulingEdit: Equatable {
    /// A new start and end, both wall clocks.
    case times(start: Date, end: Date)
    case allDay(Bool)
    /// A person or a room, in the role its group gives. The address was checked by the core.
    case invite(MeetingInvitee)
    case remove(email: String)
    case optional(email: String, Bool)
}

extension EventEditorState {
    /// The zone the assistant works in: the editor's, or the device's for an event with none.
    var schedulingZone: String { zone.isEmpty ? TimeZone.current.identifier : zone }

    var schedulingFields: SchedulingFields {
        SchedulingFields(
            start: start,
            end: end,
            allDay: allDay,
            zone: schedulingZone,
            fixed: (editing?.attendees ?? [])
                .filter { !$0.isOrganizer && $0.role == nil }
                .map { attendee in
                    MeetingInvitee(
                        name: attendee.name.isEmpty ? nil : attendee.name, email: attendee.email,
                        role: .required, kind: attendee.isRoom ? .room : nil
                    )
                },
            invitees: roster.invitees,
            organiser: organiser,
            canEditAllDay: canEditForm,
            keepsLastInvitee: roster.keepsLastInvitee
        )
    }

    /// What opens the assistant for this editor, or `nil` where no meeting can be organised.
    var schedulingOpen: SchedulingIntent? {
        guard canInvite, let calendar else { return nil }
        return .open(
            account: calendar.account,
            calendar: calendar.id,
            zone: schedulingZone,
            originalStart: editing?.original?.start,
            originalEnd: editing?.original?.end
        )
    }

    /// Applies one change the assistant made.
    mutating func apply(_ edit: SchedulingEdit) {
        switch edit {
        case .times(let newStart, let newEnd):
            start = newStart
            end = newEnd
        case .allDay(let value):
            if canEditForm { allDay = value }
        case .invite(let invitee):
            _ = roster.invite(invitee, organiser: organiser)
        case .remove(let email):
            if let index = roster.index(of: email), !roster.keepsLastInvitee {
                roster.remove(at: index)
            }
        case .optional(let email, let optional):
            if let index = roster.index(of: email) { roster.setOptional(optional, at: index) }
        }
    }
}
