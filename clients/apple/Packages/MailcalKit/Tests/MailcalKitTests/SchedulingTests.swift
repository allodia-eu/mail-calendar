// The scheduling assistant's client logic, tested without a view (docs/scheduling-assistant.md):
// where the core's (day, minute) lands, where a drag of the chosen time lands, the lines each
// person takes, the days the timeline asks for, and the intents built from the editor.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct SchedulingTests {
    private let swatch = Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB")

    private func row(_ address: String, _ group: SchedulingGroup) -> SchedulingRow {
        SchedulingRow(
            address: address, name: nil,
            avatar: Avatar(initials: "A", light: swatch, dark: swatch, imagePath: nil),
            group: group, state: .answered(blocks: [])
        )
    }

    private func wall(_ value: String) -> Date { EventEditorState.parseWall(value) }

    private func editor(start: String, end: String) -> EventEditorState {
        var editor = EventEditorState.create(
            default: CalendarChoice(
                account: "acct", id: "work", name: "Work", address: "eva@example.com", canInvite: true
            ),
            zone: "Europe/Amsterdam",
            now: wall(start)
        )
        editor.start = wall(start)
        editor.end = wall(end)
        return editor
    }

    // MARK: - Geometry

    @Test func aDayAndMinuteLandWhereTheHoursSay() {
        let geometry = SchedulingGeometry(hourWidth: 40)
        #expect(geometry.dayWidth == 960)
        #expect(geometry.x(day: 0, minutes: 90) == 60)
        #expect(geometry.x(day: 2, minutes: 0) == 1920)
        #expect(geometry.width(45) == 30)
    }

    @Test func aDragSnapsToFifteenMinutes() {
        let geometry = SchedulingGeometry(hourWidth: 40)
        // 10 points is 15 minutes at this scale; 7 points is 10.5 minutes, nearer 15 than 0.
        #expect(geometry.dragged(from: 600, by: 10) == 615)
        #expect(geometry.dragged(from: 600, by: 7) == 615)
        #expect(geometry.dragged(from: 600, by: 4) == 600)
        #expect(geometry.dragged(from: 600, by: -10) == 585)
        // Across midnight into the next column.
        #expect(geometry.dragged(from: 1430, by: 20) == 1455)
    }

    @Test func theTimelineOpensOnTheWorkingDay() {
        let geometry = SchedulingGeometry(hourWidth: 40)
        // 14:00 to 15:00 on the second day, opening at 08:00: in a 12-hour view the end is in view.
        let afternoon = SchedulingChosen(startDay: 1, startMinutes: 840, endDay: 1, endMinutes: 900)
        #expect(geometry.opening(afternoon, opensAt: 480, viewWidth: 480) == geometry.x(day: 1, minutes: 480))
        // In a 6-hour view the end would be out of view: an hour before the start, as an edit shows it.
        #expect(geometry.opening(afternoon, opensAt: 480, viewWidth: 240) == geometry.x(day: 1, minutes: 780))
        #expect(geometry.chosenInView(afternoon) == geometry.x(day: 1, minutes: 780))
        // Never before the first column.
        let early = SchedulingChosen(startDay: 0, startMinutes: 30, endDay: 0, endMinutes: 60)
        #expect(geometry.chosenInView(early) == 0)
    }

    @Test func anHourAtTheLeadingEdgeIsLabelledAndOneThatWouldBeCutIsNot() {
        let shown: ClosedRange<CGFloat> = 352...1_000
        // Opening on 08:00 puts its line on the edge: labelled, beside the line rather than across it.
        #expect(schedulingHourLabel(at: 352, shown: shown) == .besideLine)
        #expect(schedulingHourLabel(at: 352.5, shown: shown) == .besideLine)
        // A line just inside the edge would have its centred label cut.
        #expect(schedulingHourLabel(at: 358, shown: shown) == nil)
        #expect(schedulingHourLabel(at: 364, shown: shown) == .onLine)
        #expect(schedulingHourLabel(at: 994, shown: shown) == nil)
        #expect(schedulingHourLabel(at: 340, shown: shown) == nil)
    }

    @Test func anOffsetIsADayAndAWallClock() {
        let first = "2026-12-07"
        #expect(schedulingWallClock(first: first, offset: 0) == wall("2026-12-07T00:00:00"))
        #expect(schedulingWallClock(first: first, offset: 1440 + 615) == wall("2026-12-08T10:15:00"))
        #expect(schedulingWallClock(first: first, offset: -60) == wall("2026-12-06T23:00:00"))
    }

    @Test func aMovedMeetingKeepsItsLength() {
        let chosen = SchedulingChosen(startDay: 0, startMinutes: 960, endDay: 0, endMinutes: 1005)
        let edit = schedulingMoved(chosen, to: 1440 + 600, first: "2026-12-07")
        #expect(edit == .times(start: wall("2026-12-08T10:00:00"), end: wall("2026-12-08T10:45:00")))
    }

    // MARK: - Lines

    @Test func linesFollowTheGroupsAndEndInTheirAddFields() {
        let rows = [
            row("eva@example.com", .organiser), row("sofia@example.com", .required),
            row("room@example.com", .rooms),
        ]
        #expect(
            schedulingLines(rows, adds: true) == [
                .header(.organiser), .person(0),
                .header(.required), .person(1), .add(.required),
                .header(.optional), .add(.optional),
                .header(.rooms), .person(2), .add(.rooms),
            ])
        #expect(schedulingLines(rows, adds: false) == [.person(0), .person(1), .person(2)])
    }

    // MARK: - Days shown

    @Test func theDaysShownWidenAWeekAtATimeUpToAMonth() {
        var shown = SchedulingShownDays(first: "2026-12-07")
        #expect(shown.intent == .showDays(first: "2026-12-07", count: 7))
        let widened = (0..<5).map { _ in shown.widen() }
        #expect(widened == [true, true, true, true, false])
        #expect(shown.count == 31)
    }

    @Test func theDaysShownFollowTheEventOnlyWhenItLeavesThem() {
        var shown = SchedulingShownDays(first: "2026-12-07")
        let followed = [
            shown.follow(chosenDay: 3, firstDay: "2026-12-10"),
            shown.follow(chosenDay: 9, firstDay: "2026-12-16"),
        ]
        #expect(followed == [false, true])
        #expect(shown.first == "2026-12-16")
        let again = shown.follow(chosenDay: -1, firstDay: "2026-12-16")
        #expect(!again)
    }

    // MARK: - Intents

    @Test func anUpdateCarriesTheWallClockAndEveryone() {
        var editor = editor(start: "2026-12-07T16:00:00", end: "2026-12-07T16:45:00")
        editor.apply(.invite(schedulingInvitee("sofia@example.com", group: .required)))
        guard case .update(let start, let end, let allDay, let people) = editor.schedulingFields.update
        else {
            Issue.record("not an update")
            return
        }
        #expect(start == "2026-12-07T16:00:00")
        #expect(end == "2026-12-07T16:45:00")
        #expect(!allDay)
        #expect(people.map(\.email) == ["sofia@example.com"])
    }

    @Test func anAllDayUpdateEndsOnTheExclusiveNextDay() {
        var editor = editor(start: "2026-12-07T00:00:00", end: "2026-12-08T00:00:00")
        editor.apply(.allDay(true))
        guard case .update(let start, let end, true, _) = editor.schedulingFields.update else {
            Issue.record("not an all-day update")
            return
        }
        #expect(start == "2026-12-07")
        #expect(end == "2026-12-09")
    }

    @Test func openNeedsACalendarThatCanInvite() {
        var editor = editor(start: "2026-12-07T16:00:00", end: "2026-12-07T16:45:00")
        #expect(
            editor.schedulingOpen
                == .open(
                    account: "acct", calendar: "work", zone: "Europe/Amsterdam", originalStart: nil,
                    originalEnd: nil
                ))
        editor.calendar = CalendarChoice(account: "acct", id: "home", name: "Home")
        #expect(editor.schedulingOpen == nil)
    }

    // MARK: - Edits

    @Test func aRoomIsInvitedAsARoomAndAnOptionalPersonAsOptional() {
        var editor = editor(start: "2026-12-07T16:00:00", end: "2026-12-07T16:45:00")
        editor.apply(.invite(schedulingInvitee("room@example.com", name: "Amstel", group: .rooms)))
        editor.apply(.invite(schedulingInvitee("tom@example.com", group: .optional)))
        #expect(editor.roster.invitees.map(\.kind) == [.room, nil])
        #expect(editor.roster.invitees.map(\.role) == [.required, .optional])
        #expect(editor.roster.invitees.first?.name == "Amstel")
    }

    @Test func theCoreRefusesTheOrganiserAndATwiceInvitedAddress() {
        var editor = editor(start: "2026-12-07T16:00:00", end: "2026-12-07T16:45:00")
        editor.apply(.invite(schedulingInvitee("eva@example.com", group: .required)))
        editor.apply(.invite(schedulingInvitee("tom@example.com", group: .required)))
        editor.apply(.invite(schedulingInvitee("TOM@example.com", group: .optional)))
        #expect(editor.roster.invitees.map(\.email) == ["tom@example.com"])
    }

    @Test func roleAndRemoveFindTheRowByItsAddress() {
        var editor = editor(start: "2026-12-07T16:00:00", end: "2026-12-07T16:45:00")
        editor.apply(.invite(schedulingInvitee("tom@example.com", group: .required)))
        editor.apply(.optional(email: "TOM@example.com", true))
        #expect(editor.roster.invitees.first?.role == .optional)
        editor.apply(.remove(email: "tom@example.com"))
        #expect(editor.roster.invitees.isEmpty)
    }

    @Test func timesFromTheAssistantAreTheEditorsTimes() {
        var editor = editor(start: "2026-12-07T16:00:00", end: "2026-12-07T16:45:00")
        editor.apply(.times(start: wall("2026-12-08T10:00:00"), end: wall("2026-12-08T10:45:00")))
        #expect(editor.createArgs().start == "2026-12-08T10:00:00")
        #expect(editor.createArgs().end == "2026-12-08T10:45:00")
        #expect(editor.schedulingFields.minutes == 45)
    }
}
