// An event being created or edited on a Mac, held as the core's draft (docs/event-editor.md): every
// control sends its change through `eventDraftChange` and draws `eventDraftView`, and Save sends
// what `eventDraftSave` builds. The flyout and the editor window hold the same draft, so More
// options hands it over as it stands.
//
// A value type, as `EventEditorState` is, so a `Binding` carries it and the tests drive it without a
// view. The one thing kept beside the draft is the invitee field's own state (what is half typed,
// why an address was refused); each list it settles is sent to the draft as a change.

import Foundation
import MailcalBindings

struct EventDraftEditor {
    private(set) var draft: EventDraft
    /// What the controls draw: the core's view of `draft`, read again after every change.
    private(set) var view: EventDraftView
    var roster: InviteeRoster {
        didSet { send(.invitees(invitees: roster.invitees)) }
    }

    init(_ draft: EventDraft) {
        self.draft = draft
        view = eventDraftView(draft: draft)
        roster = InviteeRoster(
            attendees: draft.origin?.attendees ?? [],
            canEdit: draft.origin?.canEditInvitees ?? false
        ).holding(draft.values.invitees)
    }

    /// Makes `change` through the core.
    mutating func send(_ change: EventDraftChange) {
        draft = eventDraftChange(draft: draft, change: change)
        view = eventDraftView(draft: draft)
    }

    /// The write Save dispatches, or `nil` while the view lists a problem.
    var save: Intent? { eventDraftSave(draft: draft, words: .catalog) }

    /// Why Save is not offered, as the form says it; `nil` when it is.
    var problem: String? {
        switch view.problems.first {
        case .title: L10n.event_title_missing()
        case .range: L10n.event_editor_invalid()
        case nil: nil
        }
    }

    /// The sentence over the window's form, from the scope the draft was opened with: one
    /// occurrence, or the whole series; none for an event that does not repeat.
    var scopeBanner: String? {
        switch view.scope {
        case .occurrence: L10n.event_scope_banner_occurrence()
        case .series: L10n.event_series_note()
        case .new, .event: nil
        }
    }

    // MARK: - Days and times as the pickers hold them

    /// The start's day, as a device-calendar date carrying its numbers.
    var startDay: Date { EventEditorState.parseWall(view.startDate) }
    /// The end's day: the last an all-day event covers, the day a timed one ends on.
    var endDay: Date { EventEditorState.parseWall(view.endDate) }

    mutating func setStartDay(_ day: Date) {
        send(.startDate(date: EventEditorState.dateOnly(day)))
    }

    mutating func setEndDay(_ day: Date) {
        send(.endDate(date: EventEditorState.dateOnly(day)))
    }

    /// The start and end as the scheduling assistant holds them: wall clocks, or for an all-day
    /// event its first and last day.
    private var wallStart: Date { at(view.startDate, view.startMinutes) }
    private var wallEnd: Date { at(view.endDate, view.endMinutes) }

    private func at(_ day: String, _ minutes: UInt32) -> Date {
        EventEditorState.parseWall(day).addingTimeInterval(TimeInterval(minutes) * 60)
    }

    /// The zone the assistant works in: the draft's, or the device's for one with none.
    private var zone: String { draft.zone.isEmpty ? TimeZone.current.identifier : draft.zone }
}

extension EventDraftEditor: EventPeopleEditor {
    var organiser: String { view.organiser }
    var canInvite: Bool { view.offersInvitees }
    var isNewEvent: Bool { draft.origin == nil }
    var storedAttendees: [EventAttendee] { draft.origin?.attendees ?? [] }

    var schedulingFields: SchedulingFields {
        SchedulingFields(
            start: view.allDay ? startDay : wallStart,
            end: view.allDay ? endDay : wallEnd,
            allDay: view.allDay,
            zone: zone,
            fixed: fixedInvitees,
            invitees: roster.invitees,
            organiser: organiser,
            canEditAllDay: true,
            keepsLastInvitee: roster.keepsLastInvitee
        )
    }

    var schedulingOpen: SchedulingIntent? {
        guard view.offersInvitees, let calendar = view.calendar else { return nil }
        // The assistant draws the meeting's own busy period as the meeting, so an edit names the
        // time it was opened at; an all-day event has none to name.
        let opened = draft.opened
        let original = draft.origin != nil && !opened.allDay
        return .open(
            account: calendar.account,
            calendar: calendar.id,
            zone: zone,
            originalStart: original ? Self.wall(opened.startDate, opened.startMinutes) : nil,
            originalEnd: original ? Self.wall(opened.endDate, opened.endMinutes) : nil
        )
    }

    mutating func apply(_ edit: SchedulingEdit) {
        switch edit {
        case .times(let start, let end):
            // The start first, which moves the end with it; then the end where it was put.
            send(.startDate(date: EventEditorState.dateOnly(start)))
            if !view.allDay { send(.startTime(minutes: Self.minutes(start))) }
            send(.endDate(date: EventEditorState.dateOnly(end)))
            if !view.allDay { send(.endTime(minutes: Self.minutes(end))) }
        case .allDay(let allDay):
            send(.allDay(allDay: allDay))
        case .invite, .remove, .optional:
            applyToRoster(edit)
        }
    }

    /// A day and minutes since midnight as the detail writes a wall clock.
    static func wall(_ day: String, _ minutes: UInt32) -> String {
        String(format: "%@T%02d:%02d:00", day, minutes / 60, minutes % 60)
    }

    /// The minutes since midnight a wall clock shows.
    static func minutes(_ date: Date) -> UInt32 {
        let parts = Calendar.current.dateComponents([.hour, .minute], from: date)
        return UInt32((parts.hour ?? 0) * 60 + (parts.minute ?? 0))
    }
}
