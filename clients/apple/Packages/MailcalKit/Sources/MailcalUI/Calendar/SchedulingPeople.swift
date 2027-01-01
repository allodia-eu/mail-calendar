// The people beside the scheduling assistant's timeline, one line each, level with the timeline's:
// group headings, a person or room with their avatar, and the field that adds to each group. Who
// may be added is the core's answer (`checkMeetingInvitee`), the check the editor's own field asks;
// rooms are listed by the core (`scheduling_rooms`), and a room typed by its address is taken too
// (docs/scheduling-assistant.md, rule 13).

import MailcalBindings
import SwiftUI

struct SchedulingPeople: View {
    let snapshot: SchedulingSnapshot
    let lines: [SchedulingLine]
    let fields: SchedulingFields
    let rooms: SchedulingRooms
    let lineHeight: CGFloat
    let apply: (SchedulingEdit) -> Void
    var suggestionsFor: ((String) async -> RecipientSuggestions)?
    /// Told why an address could not be added, or `nil` once one was.
    let refused: (InviteeCheck?) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(lines, id: \.self) { line in
                content(line)
                    .frame(height: lineHeight)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    @ViewBuilder
    private func content(_ line: SchedulingLine) -> some View {
        switch line {
        case .header(let group):
            Text(group.title)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(.secondary)
                .accessibilityAddTraits(.isHeader)
        case .person(let index):
            if snapshot.rows.indices.contains(index) {
                SchedulingPersonLine(row: snapshot.rows[index], fields: fields, apply: apply)
            }
        case .add(let group):
            SchedulingAddField(
                group: group, fields: fields, rooms: group == .rooms ? rooms : nil,
                suggestionsFor: group == .rooms ? nil : suggestionsFor, apply: apply, refused: refused
            )
        }
    }
}

/// A person's avatar, or a room's glyph in its place.
struct SchedulingRowMark: View {
    let row: SchedulingRow
    let diameter: CGFloat

    var body: some View {
        if row.group == .rooms {
            Image(systemName: "building.2")
                .font(.system(size: diameter * 0.5))
                .foregroundStyle(.secondary)
                .frame(width: diameter, height: diameter)
                .background(Circle().fill(.quaternary))
                .accessibilityHidden(true)
        } else {
            AvatarView(avatar: row.avatar, diameter: diameter)
        }
    }
}

/// One person or room: the avatar, the name, and what is known or being asked.
struct SchedulingPersonLine: View {
    let row: SchedulingRow
    let fields: SchedulingFields
    let apply: (SchedulingEdit) -> Void
    var avatar: CGFloat = 26

    var body: some View {
        HStack(spacing: 8) {
            // The person is one element; their menu, named for them, is another, so the name is
            // not read twice.
            HStack(spacing: 8) {
                SchedulingRowMark(row: row, diameter: avatar)
                VStack(alignment: .leading, spacing: 1) {
                    Text(row.shown).lineLimit(1).truncationMode(.middle)
                    if case .loading(let control) = row.state {
                        ControlRunningNote(control: control, title: L10n.scheduling_loading())
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    } else if let second = row.secondLine {
                        Text(second).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
            }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("scheduling-row-\(row.address)")
            Spacer(minLength: 4)
            if let invitee = fields.editable(row.address) { menu(invitee) }
        }
    }

    /// Optional or required, and remove, for a row the organiser edits.
    private func menu(_ invitee: MeetingInvitee) -> some View {
        Menu {
            if row.group != .rooms {
                Toggle(
                    L10n.event_attendee_optional(),
                    isOn: Binding(
                        get: { invitee.role == .optional },
                        set: { apply(.optional(email: invitee.email, $0)) }
                    )
                )
            }
            Button(L10n.event_invitee_remove(name: row.shown), role: .destructive) {
                apply(.remove(email: invitee.email))
            }
            .disabled(fields.keepsLastInvitee)
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .menuStyle(.button)
        .buttonStyle(.borderless)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel(row.shown)
    }
}

/// The field at the foot of a group: an address typed or completed is invited into that group.
/// The rooms group offers the account's listed rooms beside it.
private struct SchedulingAddField: View {
    let group: SchedulingGroup
    let fields: SchedulingFields
    let rooms: SchedulingRooms?
    let suggestionsFor: ((String) async -> RecipientSuggestions)?
    let apply: (SchedulingEdit) -> Void
    let refused: (InviteeCheck?) -> Void

    @State private var text = ""

    var body: some View {
        HStack(spacing: 6) {
            RecipientField(
                label: L10n.event_invitee_field(),
                text: Binding(get: { text }, set: changed),
                suggestionsFor: suggestionsFor,
                onSubmit: { text = invite(currentRecipientToken(text)) ? "" : text },
                bordered: true
            )
            .accessibilityIdentifier("scheduling-add-\(group)")
            if let rooms, !rooms.rooms.isEmpty { roomMenu(rooms) }
        }
    }

    /// Every finished address moves out of the field into the group; one the core refuses stays.
    private func changed(_ value: String) {
        var left = currentRecipientToken(value)
        for address in committedRecipients(value) where !invite(address) {
            left = address
        }
        text = left
    }

    private func invite(_ typed: String, name: String? = nil) -> Bool {
        guard !typed.isEmpty else { return true }
        let check = checkMeetingInvitee(typed: typed, invited: fields.invited, organiser: fields.organiser)
        guard case .valid(let address) = check else {
            refused(check)
            return false
        }
        refused(nil)
        apply(.invite(schedulingInvitee(address, name: name, group: group)))
        return true
    }

    private func roomMenu(_ rooms: SchedulingRooms) -> some View {
        Menu {
            ForEach(rooms.rooms, id: \.address) { room in
                Button {
                    _ = invite(room.address, name: room.name)
                } label: {
                    Text(room.name ?? room.address)
                    if let capacity = room.capacity {
                        Text(L10n.scheduling_room_capacity(count: Int(capacity)))
                    }
                }
                .disabled(fields.invited.contains { $0.caseInsensitiveCompare(room.address) == .orderedSame })
            }
        } label: {
            Image(systemName: "building.2")
        }
        .menuStyle(.button)
        .buttonStyle(.borderless)
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel(L10n.scheduling_rooms_title())
        .accessibilityIdentifier("scheduling-rooms")
    }
}
