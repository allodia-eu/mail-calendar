// The editor's Video meeting row (docs/conferencing.md, rules 9 to 11), tested without a view: what
// it offers, what it opens showing, and what a save sends.

import Foundation
import MailcalBindings
import Testing

@testable import MailcalUI

@Suite struct EventEditorMeetingTests {
    private let teams = MeetingOption(id: "server:teams", name: "Microsoft Teams")
    private let jitsi = MeetingOption(id: "jitsi", name: "Jitsi Meet")

    private var now: Date {
        Calendar.current.date(from: DateComponents(year: 2026, month: 8, day: 1, hour: 9, minute: 15))!
    }

    private func calendar(_ choices: [MeetingOption], id: String = "work") -> CalendarChoice {
        CalendarChoice(account: "acct", id: id, name: id, meetingChoices: choices)
    }

    private func editing(_ meeting: EditorMeeting?, choices: [MeetingOption]) -> EventEditorState {
        let detail = EventDetail(
            account: "acct",
            key: "/cal/e.ics",
            calendar: "work",
            title: "Standup",
            allDay: false,
            timezone: "Europe/Amsterdam",
            start: "2026-08-03T09:00:00",
            end: "2026-08-03T09:30:00",
            location: nil,
            notes: nil,
            reminderMinutes: nil,
            recurrence: nil,
            repeatSummary: nil,
            repeatDraft: nil,
            isRecurring: false,
            canWrite: true,
            canEditInvitees: false,
            myAnswer: nil,
            occurrenceStart: "",
            attendees: [],
            editorMeeting: meeting
        )
        return EventEditorState.edit(detail, calendarName: "Work", meetingChoices: choices)
    }

    @Test func aNewEventStartsWithNoMeetingAndOffersTheCalendarsChoices() {
        var editor = EventEditorState.create(default: calendar([teams, jitsi]), zone: "UTC", now: now)
        editor.title = "Review"
        #expect(editor.showsMeetingRow)
        #expect(editor.meetingOptions.map(\.label) == [L10n.event_meeting_none(), "Microsoft Teams", "Jitsi Meet"])
        #expect(editor.createArgs().meeting == nil)

        editor.meeting = .choice("jitsi")
        #expect(editor.createArgs().meeting == .set(choice: "jitsi", words: .catalog))
    }

    @Test func aMeetingMadeThroughAnAccountIsNamedWithTheAccount() {
        let talk = MeetingOption(
            id: "account:nextcloud-talk:alice@dav:cloud.example.org",
            name: "Nextcloud Talk",
            through: "alice@cloud.example.org"
        )
        let editor = EventEditorState.create(default: calendar([teams, talk, jitsi]), zone: "UTC", now: now)
        #expect(
            editor.meetingOptions.map(\.label) == [
                L10n.event_meeting_none(),
                "Microsoft Teams",
                L10n.event_meeting_through(service: "Nextcloud Talk", account: "alice@cloud.example.org"),
                "Jitsi Meet",
            ])
    }

    /// Each Zoom account connected for meetings alone is a choice of its own, named by its address
    /// (docs/conferencing.md rule 17).
    @Test func eachZoomAccountIsAChoiceNamedWithItsAddress() {
        let zoomA = MeetingOption(id: "account:zoom:a@zoom.us", name: "Zoom", through: "a@example.com")
        let zoomB = MeetingOption(id: "account:zoom:b@zoom.us", name: "Zoom", through: "b@example.com")
        let editor = EventEditorState.create(default: calendar([teams, zoomA, zoomB]), zone: "UTC", now: now)
        #expect(
            editor.meetingOptions.map(\.label) == [
                L10n.event_meeting_none(),
                "Microsoft Teams",
                L10n.event_meeting_through(service: "Zoom", account: "a@example.com"),
                L10n.event_meeting_through(service: "Zoom", account: "b@example.com"),
            ])
    }

    @Test func aChoiceTheEventDoesNotHaveYetSaysTheLinkComesAtTheSave() {
        var editor = EventEditorState.create(default: calendar([teams, jitsi]), zone: "UTC", now: now)
        #expect(!editor.announcesMeeting)
        editor.meeting = .choice("server:teams")
        #expect(editor.announcesMeeting)
        editor.meeting = .none
        #expect(!editor.announcesMeeting)

        let opened = editing(EditorMeeting(name: "Microsoft Teams", choice: "server:teams"), choices: [teams, jitsi])
        #expect(!opened.announcesMeeting, "the event already has this meeting")
        var replaced = opened
        replaced.meeting = .choice("jitsi")
        #expect(replaced.announcesMeeting)
    }

    private func inviting(_ choices: [MeetingOption], default defaultMeeting: String?, id: String = "work")
        -> CalendarChoice
    {
        CalendarChoice(
            account: "acct", id: id, name: id, canInvite: true, meetingChoices: choices,
            defaultMeeting: defaultMeeting
        )
    }

    private func invite(_ editor: inout EventEditorState) {
        editor.inviteeFieldChanged("grace@test.local")
        let taken = editor.takeTypedInvitee()
        #expect(taken)
    }

    @Test func aNewEventTakesItsCalendarsDefaultOnceItHasAnInvitee() {
        var editor = EventEditorState.create(
            default: inviting([teams, jitsi], default: "jitsi"), zone: "UTC", now: now)
        editor.title = "Review"
        #expect(editor.effectiveMeeting == .none, "an event with nobody invited makes no meeting")
        #expect(editor.createArgs().meeting == nil)

        invite(&editor)
        #expect(editor.effectiveMeeting == .choice("jitsi"))
        #expect(editor.announcesMeeting)
        #expect(editor.createArgs().meeting == .set(choice: "jitsi", words: .catalog))
    }

    @Test func aPickInTheRowOutranksTheDefault() {
        var editor = EventEditorState.create(
            default: inviting([teams, jitsi], default: "jitsi"), zone: "UTC", now: now)
        editor.title = "Review"
        editor.meeting = .none
        invite(&editor)
        #expect(editor.effectiveMeeting == .none)
        #expect(editor.createArgs().meeting == nil)

        editor.meeting = .choice("server:teams")
        #expect(editor.createArgs().meeting == .set(choice: "server:teams", words: .catalog))
    }

    @Test func anUntouchedRowFollowsTheNewCalendarsDefault() {
        var editor = EventEditorState.create(
            default: inviting([teams, jitsi], default: "jitsi"), zone: "UTC", now: now)
        invite(&editor)
        editor.calendar = inviting([teams], default: "server:teams", id: "office")
        #expect(editor.effectiveMeeting == .choice("server:teams"))
        editor.calendar = inviting([teams], default: nil, id: "plain")
        #expect(editor.effectiveMeeting == .none)
    }

    @Test func anEditNeverTakesADefault() {
        let editor = editing(nil, choices: [teams, jitsi])
        #expect(editor.effectiveMeeting == .none)
        #expect(editor.updateArgs(thisOccurrenceOnly: false).meeting == nil)
    }

    @Test func aCalendarWithNoChoicesDrawsNoRow() {
        let editor = EventEditorState.create(default: calendar([]), zone: "UTC", now: now)
        #expect(!editor.showsMeetingRow)
    }

    @Test func aChoiceTheNewCalendarLacksGoesBackToNone() {
        var editor = EventEditorState.create(default: calendar([teams, jitsi]), zone: "UTC", now: now)
        editor.title = "Review"
        editor.meeting = .choice("server:teams")
        editor.calendar = calendar([jitsi], id: "home")
        #expect(editor.effectiveMeeting == .none)
        #expect(editor.createArgs().meeting == nil)
    }

    @Test func anEditOpensOnTheMeetingAndLeavesItAloneUntilTheRowChanges() {
        var editor = editing(EditorMeeting(name: "Microsoft Teams", choice: "server:teams"), choices: [teams, jitsi])
        #expect(editor.meeting == .choice("server:teams"))
        #expect(editor.updateArgs(thisOccurrenceOnly: false).meeting == nil)

        editor.meeting = .choice("jitsi")
        #expect(editor.updateArgs(thisOccurrenceOnly: false).meeting == .set(choice: "jitsi", words: .catalog))

        editor.meeting = .none
        #expect(editor.updateArgs(thisOccurrenceOnly: false).meeting == .remove)
        // A meeting belongs to the series.
        #expect(editor.updateArgs(thisOccurrenceOnly: true).meeting == nil)
    }

    @Test func aMeetingNoChoiceMakesIsShownByNameAndCanOnlyBeTakenOff() {
        var editor = editing(EditorMeeting(name: "Zoom", choice: nil), choices: [jitsi])
        #expect(editor.meeting == .current)
        #expect(editor.meetingOptions.map(\.label) == [L10n.event_meeting_none(), "Zoom", "Jitsi Meet"])
        #expect(editor.updateArgs(thisOccurrenceOnly: false).meeting == nil)

        editor.meeting = .none
        #expect(editor.updateArgs(thisOccurrenceOnly: false).meeting == .remove)
    }

    @Test func aMeetingOnACalendarThatOffersNoneCanStillBeTakenOff() {
        let editor = editing(EditorMeeting(name: nil, choice: "jitsi"), choices: [])
        #expect(editor.showsMeetingRow)
        #expect(editor.meetingOptions.map(\.label) == [L10n.event_meeting_none(), L10n.event_video_meeting()])
        #expect(editor.effectiveMeeting == .choice("jitsi"))
    }
}
