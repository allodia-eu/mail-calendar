// The Mac's hold on the core's event draft, tested without a view: an invitee settled in the field
// reaches the draft Save reads, the scheduling assistant's time lands as the end and start the core
// keeps, the window's banner follows the scope, and the notes load as the plain-text bundle needs.
// `eventDraftChange`, `eventDraftView` and `eventDraftSave` are the real ones, linked from the
// xcframework.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct EventDraftEditorTests {
    private let calendar = CalendarRow(
        account: "acc", accountAddress: "me@test.local", id: "work", name: "Work",
        color: CalendarColor(
            hex: "#3366CC",
            light: Swatch(background: "#3366CC", text: "#FFFFFF", border: "#3366CC"),
            dark: Swatch(background: "#3366CC", text: "#FFFFFF", border: "#3366CC")
        ),
        visible: true, canWrite: true, canInvite: true,
        isDefault: true
    )

    private func values(title: String = "") -> EventDraftValues {
        EventDraftValues(
            calendar: 0, title: title, allDay: false, startDate: "2026-12-14", startMinutes: 600,
            endDate: "2026-12-14", endMinutes: 660, location: "", notes: "", repeat: nil,
            invitees: [], meeting: .none, meetingChosen: false
        )
    }

    private func draft(scope: EventDraftScope = .new, title: String = "") -> EventDraft {
        EventDraft(
            scope: scope, origin: nil, calendars: [calendar], named: false, zone: "Europe/Amsterdam",
            values: values(title: title), opened: values()
        )
    }

    #if os(macOS)
    /// Being written until its window closes, so an update offers no restart meanwhile
    /// (docs/updates.md).
    @MainActor
    @Test func aDraftHandedToTheEditorWindowIsBeingWritten() {
        let session = AppSession()
        #expect(!session.writing)
        _ = session.events.handToWindow(EventDraftEditor(draft()))
        #expect(session.writing)
        session.events.windowClosed()
        #expect(!session.writing)
    }
    #endif

    @Test func anAddressSettledInTheFieldIsOnTheDraftSaveReads() throws {
        var editor = EventDraftEditor(draft(title: "Planning"))
        editor.inviteeFieldChanged("ana@test.local, ")
        #expect(editor.draft.values.invitees.map(\.email) == ["ana@test.local"])
        guard case .events(.create(_, _, _, _, _, _, _, _, _, _, let invitees, _)) = try #require(editor.save)
        else {
            Issue.record("Save did not build a create")
            return
        }
        #expect(invitees?.map(\.email) == ["ana@test.local"])
    }

    @Test func anAddressStillBeingTypedIsTakenBeforeTheDraftMovesOn() {
        var editor = EventDraftEditor(draft())
        editor.inviteeFieldChanged("bo@test.local")
        #expect(editor.draft.values.invitees.isEmpty)
        let taken = editor.takeTypedInvitee()
        #expect(taken)
        #expect(editor.draft.values.invitees.map(\.email) == ["bo@test.local"])
        #expect(editor.view.changed)
    }

    @Test func aDraftHandedOnKeepsItsInvitees() {
        var editor = EventDraftEditor(draft())
        editor.inviteeFieldChanged("cy@test.local, ")
        let handed = EventDraftEditor(editor.draft)
        #expect(handed.roster.invitees.map(\.email) == ["cy@test.local"])
    }

    @Test func aTimeTheAssistantPicksIsTheTimeSaved() {
        var editor = EventDraftEditor(draft(title: "Planning"))
        let day = EventEditorState.parseWall("2026-12-15")
        editor.apply(.times(
            start: day.addingTimeInterval(13.5 * 3600), end: day.addingTimeInterval(15 * 3600)
        ))
        #expect(editor.view.startDate == "2026-12-15")
        #expect(editor.view.startMinutes == 13 * 60 + 30)
        #expect(editor.view.endDate == "2026-12-15")
        #expect(editor.view.endMinutes == 15 * 60)
    }

    @Test func aMissingTitleIsSaidAndNothingIsSaved() {
        let editor = EventDraftEditor(draft())
        #expect(editor.problem == L10n.event_title_missing())
        #expect(editor.save == nil)
    }

    @Test func theBannerFollowsTheScope() {
        #expect(EventDraftEditor(draft(scope: .occurrence)).scopeBanner == L10n.event_scope_banner_occurrence())
        #expect(EventDraftEditor(draft(scope: .series)).scopeBanner == L10n.event_series_note())
        #expect(EventDraftEditor(draft(scope: .event)).scopeBanner == nil)
        #expect(EventDraftEditor(draft()).scopeBanner == nil)
    }

    @Test func anEndIsWordedWithHowLongTheEventLasts() {
        #expect(eventDuration(30) == L10n.event_duration_minutes(count: 30))
        #expect(eventDuration(60) == L10n.event_duration_hours(count: 1))
        #expect(eventDuration(150) == L10n.event_duration_hours_minutes(hours: "2", minutes: "30"))
    }

    @Test func noNotesLeaveThePlaceholderShowing() {
        let script = EventNotesEditor.loadScript("", placeholder: "Add notes")
        #expect(script == #"window.setComposerPlainText(true);window.setSignatureBody("", "Add notes");"#)
        #expect(EventNotesEditor.loadScript("Room 4", placeholder: "Add notes").hasSuffix(
            #"window.setPlainText("Room 4");"#
        ))
    }

    @Test func notesThatOnlyGainedALineBreakAreUnchanged() {
        #expect(EventNotesEditor.same("Room 4\n", "Room 4"))
        #expect(EventNotesEditor.same("Line one\nline two", "Line one\r\nline two"))
        #expect(!EventNotesEditor.same("Room 5", "Room 4"))
    }
}
