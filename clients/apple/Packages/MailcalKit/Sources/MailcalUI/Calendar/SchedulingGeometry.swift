// The scheduling assistant's arithmetic, kept apart from its views so it can be tested: where the
// core's unit-free (day, minute) lands on the timeline, where a drag of the chosen time lands, which
// line each person takes and which days the timeline asks for. The core decides every block; this
// only multiplies by points (docs/scheduling-assistant.md, docs/calendar.md §7).

import Foundation
import MailcalBindings

/// Minutes in a day column.
let schedulingDayMinutes = 1440

/// How far a dragged time moves at a time: rule 12's step.
let schedulingSnapMinutes = 15

extension SchedulingChosen {
    /// The start, in minutes from the first column's midnight.
    var startOffset: Int { Int(startDay) * schedulingDayMinutes + Int(startMinutes) }
    /// The end, same terms.
    var endOffset: Int { Int(endDay) * schedulingDayMinutes + Int(endMinutes) }
}

/// The timeline's scale: points per hour, and so per day.
struct SchedulingGeometry: Equatable {
    var hourWidth: CGFloat

    var dayWidth: CGFloat { hourWidth * 24 }

    /// Where `offset` minutes from the first column's midnight lands.
    func x(_ offset: Int) -> CGFloat { CGFloat(offset) / 60 * hourWidth }

    func x(day: UInt32, minutes: UInt32) -> CGFloat {
        x(Int(day) * schedulingDayMinutes + Int(minutes))
    }

    /// The width of a stretch of `minutes`.
    func width(_ minutes: Int) -> CGFloat { CGFloat(minutes) / 60 * hourWidth }

    /// Where a start at `offset`, dragged by `dx` points, lands: on a 15-minute step.
    func dragged(from offset: Int, by dx: CGFloat) -> Int {
        Self.snapped(offset + Int((dx / hourWidth * 60).rounded()))
    }

    /// Where the leading edge goes for the chosen time to show, an hour of context before it.
    func chosenInView(_ chosen: SchedulingChosen) -> CGFloat {
        max(x(chosen.startOffset) - hourWidth, 0)
    }

    /// Where the leading edge goes when the timeline opens in a view `viewWidth` wide: the core's
    /// `opensAt` on the chosen time's first day, or where an edit shows the chosen time when its
    /// end would be out of view from there (rule 14).
    func opening(_ chosen: SchedulingChosen, opensAt: UInt32, viewWidth: CGFloat) -> CGFloat {
        let open = max(x(Int(chosen.startDay) * schedulingDayMinutes + Int(opensAt)), 0)
        return x(chosen.endOffset) <= open + viewWidth ? open : chosenInView(chosen)
    }

    /// `minutes` on the nearest 15-minute step.
    static func snapped(_ minutes: Int) -> Int {
        Int((Double(minutes) / Double(schedulingSnapMinutes)).rounded()) * schedulingSnapMinutes
    }
}

/// The wall clock `offset` minutes after midnight of `first` (`YYYY-MM-DD`), as the editor holds
/// one: a whole number of days, then the clock on that day, so a day the clock changes on keeps
/// its wall-clock numbers.
func schedulingWallClock(first: String, offset: Int) -> Date {
    let calendar = Calendar.current
    let days = Int((Double(offset) / Double(schedulingDayMinutes)).rounded(.down))
    let minutes = offset - days * schedulingDayMinutes
    let day0 = EventEditorState.parseWall(first)
    let day = calendar.date(byAdding: .day, value: days, to: day0) ?? day0
    return calendar.date(
        bySettingHour: minutes / 60, minute: minutes % 60, second: 0, of: day
    ) ?? day
}

/// The editor's new times for the chosen time moved to start at `offset`, its length kept.
func schedulingMoved(
    _ chosen: SchedulingChosen, to offset: Int, first: String
) -> SchedulingEdit {
    let length = chosen.endOffset - chosen.startOffset
    return .times(
        start: schedulingWallClock(first: first, offset: offset),
        end: schedulingWallClock(first: first, offset: offset + length)
    )
}

/// One line of the grid, the people column and the timeline alike, so the two stay level.
enum SchedulingLine: Hashable {
    /// A group's heading.
    case header(SchedulingGroup)
    /// A person or room: an index into the snapshot's rows.
    case person(Int)
    /// The field that adds somebody to a group.
    case add(SchedulingGroup)
}

/// The lines a snapshot draws, in the core's group order. With `adds`, each group that takes new
/// people (all but the organiser) is headed and ends in its add field, even while it is empty;
/// without, the lines are the people alone, as the phone's strip draws them.
func schedulingLines(_ rows: [SchedulingRow], adds: Bool) -> [SchedulingLine] {
    guard adds else { return rows.indices.map(SchedulingLine.person) }
    let groups: [SchedulingGroup] = [.organiser, .required, .optional, .rooms]
    return groups.flatMap { group -> [SchedulingLine] in
        let people = rows.indices.filter { rows[$0].group == group }.map(SchedulingLine.person)
        if group == .organiser {
            return people.isEmpty ? [] : [.header(group)] + people
        }
        return [.header(group)] + people + [.add(group)]
    }
}

/// The days the full view shows: from the event's first day, a week, widened a week at a time as
/// the timeline is scrolled to its end, and never past the month the core takes (rule 9).
struct SchedulingShownDays: Equatable {
    static let week = 7
    static let most = 31

    var first: String
    var count = week

    var intent: SchedulingIntent { .showDays(first: first, count: UInt32(count)) }

    /// A week more, if the month is not reached; `false` when nothing changed.
    mutating func widen() -> Bool {
        guard count < Self.most else { return false }
        count = min(count + Self.week, Self.most)
        return true
    }

    /// Follows the event to `firstDay` when its start left the days shown; `false` when it did not.
    mutating func follow(chosenDay: Int32, firstDay: String) -> Bool {
        guard chosenDay < 0 || Int(chosenDay) >= count, first != firstDay else { return false }
        first = firstDay
        return true
    }
}

/// What a new person in `group` is invited as.
func schedulingInvitee(_ address: String, name: String? = nil, group: SchedulingGroup)
    -> MeetingInvitee
{
    MeetingInvitee(
        name: name, email: address, role: group == .optional ? .optional : .required,
        kind: group == .rooms ? .room : nil
    )
}
