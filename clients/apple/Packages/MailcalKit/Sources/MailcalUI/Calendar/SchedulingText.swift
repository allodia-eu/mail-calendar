// The scheduling assistant's words and colours: every state the core names, worded from the
// catalog (`scheduling_*`), and how each block kind is drawn. The core decides which kind a period
// is; this file only says how each one looks and reads.

import MailcalBindings
import SwiftUI

extension SchedulingBlockKind {
    /// Every kind, in the legend's order.
    static let legend: [SchedulingBlockKind] = [
        .busy, .tentative, .outOfOffice, .workingElsewhere, .unavailable, .thisMeeting,
        .noInformation,
    ]

    var name: String {
        switch self {
        case .busy: L10n.scheduling_block_busy()
        case .tentative: L10n.scheduling_block_tentative()
        case .outOfOffice: L10n.scheduling_block_out_of_office()
        case .workingElsewhere: L10n.scheduling_block_working_elsewhere()
        case .unavailable: L10n.scheduling_block_unavailable()
        case .thisMeeting: L10n.scheduling_block_this_meeting()
        case .noInformation: L10n.scheduling_block_no_information()
        }
    }

    /// How the kind is drawn, quietly (rule 16): no block is the accent at full strength. Busy's
    /// hairline edge, in the full accent, is what keeps 3:1 against the surface.
    var look: SchedulingBlockLook {
        let accent = Color.accentColor
        // A muted plum of its own, between the two appearances.
        let away = Color(red: 0.58, green: 0.46, blue: 0.64)
        return switch self {
        case .busy: SchedulingBlockLook(fill: accent.opacity(0.4), edge: accent)
        case .tentative: SchedulingBlockLook(fill: accent.opacity(0.22), edge: accent.opacity(0.6))
        case .workingElsewhere: SchedulingBlockLook(fill: accent.opacity(0.1), edge: accent.opacity(0.4))
        case .outOfOffice: SchedulingBlockLook(fill: away.opacity(0.4), edge: away.opacity(0.8))
        case .unavailable: SchedulingBlockLook(fill: Color.gray.opacity(0.3), edge: nil)
        case .thisMeeting: SchedulingBlockLook(fill: accent.opacity(0.08), edge: accent, edgeWidth: 1.5)
        case .noInformation: SchedulingBlockLook(fill: .clear, edge: nil, hatch: Color.primary.opacity(0.15))
        }
    }
}

/// A block kind's fill, its edge and any hatching.
struct SchedulingBlockLook {
    let fill: Color
    let edge: Color?
    var edgeWidth: CGFloat = 1
    var hatch: Color?

    /// Draws the look into `rect`: rounded ends, the fill, the hatch, then the edge inside it.
    func paint(_ rect: CGRect, in context: GraphicsContext) {
        let shape = Path(roundedRect: rect, cornerRadius: min(rect.height, rect.width) / 2)
        context.fill(shape, with: .color(fill))
        if let hatch {
            var hatched = context
            hatched.clip(to: shape)
            hatched.translateBy(x: rect.minX, y: rect.minY)
            hatched.stroke(holdHatchPath(size: rect.size), with: .color(hatch), lineWidth: 1)
        }
        if let edge, rect.width > edgeWidth * 2 {
            let inset = rect.insetBy(dx: edgeWidth / 2, dy: edgeWidth / 2)
            context.stroke(
                Path(roundedRect: inset, cornerRadius: min(inset.height, inset.width) / 2),
                with: .color(edge),
                lineWidth: edgeWidth
            )
        }
    }
}

extension SchedulingGroup {
    var title: String {
        switch self {
        case .organiser: L10n.scheduling_group_organiser()
        case .required: L10n.scheduling_group_required()
        case .optional: L10n.scheduling_group_optional()
        case .rooms: L10n.scheduling_group_rooms()
        }
    }
}

extension SchedulingUnknownReason {
    var text: String {
        switch self {
        case .notFound: L10n.scheduling_unknown_not_found()
        case .notPermitted: L10n.scheduling_unknown_not_permitted()
        case .rangeTooLarge: L10n.scheduling_unknown_range_too_large()
        case .notAnswered: L10n.scheduling_unknown_not_answered()
        }
    }
}

extension SchedulingNotOffered {
    var text: String {
        switch self {
        case .serverCannot: L10n.scheduling_not_offered_server()
        case .accountCannot: L10n.scheduling_not_offered_account()
        }
    }
}

extension SchedulingRow {
    /// The name, or the address where none is known.
    var shown: String { name.flatMap { $0.isEmpty ? nil : $0 } ?? address }

    /// The words under the name: why nothing is known, or nothing.
    var note: String? {
        if case .unknown(let reason) = state { return reason.text }
        return nil
    }

    /// The line under the name: why nothing is known, else the address where a name took its place.
    var secondLine: String? {
        note ?? (shown == address ? nil : address)
    }
}

/// The summary line (rule 11). `nil` from the core is never "everyone is free".
func schedulingSummary(_ everyoneFree: Bool?) -> (text: String, symbol: String, tint: Color) {
    switch everyoneFree {
    case true?: (L10n.scheduling_everyone_free(), "checkmark.circle.fill", .green)
    case false?: (L10n.scheduling_someone_busy(), "exclamationmark.circle.fill", .orange)
    case nil: (L10n.scheduling_not_everyone_checked(), "questionmark.circle", .secondary)
    }
}

/// What a suggestion adds below its time: the optional people busy, the people not checked.
func schedulingSuggestionNotes(_ suggestion: SchedulingSuggestion) -> [String] {
    var notes: [String] = []
    if suggestion.optionalBusy > 0 {
        notes.append(L10n.scheduling_suggestion_optional_busy(count: Int(suggestion.optionalBusy)))
    }
    if suggestion.notChecked > 0 {
        notes.append(L10n.scheduling_suggestion_not_checked(count: Int(suggestion.notChecked)))
    }
    return notes
}

/// The rooms listing's note, where it has one to say.
func schedulingRoomsNote(_ rooms: SchedulingRooms) -> String? {
    switch rooms.state {
    case .notAsked: return nil
    case .loading: return L10n.scheduling_rooms_loading()
    case .notOffered: return L10n.scheduling_rooms_none()
    case .failed: return L10n.scheduling_rooms_failed()
    case .listed:
        switch rooms.coverage {
        case .complete: return nil
        case .visibleOnly: return L10n.scheduling_rooms_visible_only()
        case .notListed: return L10n.scheduling_rooms_not_listed()
        }
    }
}

/// A day column's heading: "Mon 7 Dec".
func schedulingDayHeading(_ day: GridDay) -> String {
    EventEditorState.parseWall(day.date).formatted(
        .dateTime.weekday(.abbreviated).day().month(.abbreviated).locale(L10n.appLocale)
    )
}

/// A suggestion's time: "Tue 8 Dec, 10:00–10:45".
func schedulingSuggestionTime(_ suggestion: SchedulingSuggestion, use24Hour: Bool) -> String {
    let day = EventEditorState.parseWall(suggestion.start).formatted(
        .dateTime.weekday(.abbreviated).day().month(.abbreviated).locale(L10n.appLocale)
    )
    let time = timeRange(
        Int(suggestion.startMinutes), Int(suggestion.endMinutes), use24Hour: use24Hour
    )
    return "\(day), \(time)"
}

/// What a block says to a screen reader: its kind, its time and its day.
func schedulingBlockLabel(_ block: SchedulingBlock, days: [GridDay], use24Hour: Bool) -> String {
    let day = days.indices.contains(Int(block.day)) ? schedulingDayHeading(days[Int(block.day)]) : ""
    let time = timeRange(Int(block.startMinutes), Int(block.endMinutes), use24Hour: use24Hour)
    return [block.kind.name, time, day].filter { !$0.isEmpty }.joined(separator: ", ")
}
