// The event editor's state and the payloads it produces, a value type, deliberately, so the whole
// of the create/edit logic (validity, the all-day inclusive↔exclusive conversion, which fields are
// frozen on edit, the wall-clock-vs-UTC create form) is testable without a view (mirrors Android's
// EventEditorState).
//
// The load-bearing rule: **times are the event's own wall clock.** On CREATE that is the device's
// zone (so a created event reads back the same clock on edit, see build_event_draft's `timezone`);
// on EDIT it is the event's own zone, which the detail read already gave us. The editor never
// converts between zones, it edits wall-clock numbers (held as `Date`s in the device calendar) and
// states which zone they are in, and the core keeps the event in that zone.

import Foundation
import MailcalBindings

/// A calendar a create can target, or the calendar an edited event sits in. `address` is the
/// owning account's, the organiser of a meeting created here, and `canInvite` is the core's
/// `CalendarRow.canInvite`: whether a meeting may be organised here at all.
struct CalendarChoice: Equatable {
    let account: String
    let id: String
    let name: String
    var address = ""
    var canInvite = false
    /// The video meetings the core says the editor may put on an event here.
    var meetingChoices: [MeetingOption] = []
    /// The one of them a new event here takes once it has an invitee: the core's
    /// `CalendarRow.defaultMeeting`.
    var defaultMeeting: String? = nil
}

extension CalendarRow {
    /// The choice this calendar row offers.
    var choice: CalendarChoice {
        CalendarChoice(
            account: account, id: id, name: name, address: accountAddress, canInvite: canInvite,
            meetingChoices: meetingChoices, defaultMeeting: defaultMeeting
        )
    }
}

/// The event an editor is editing (absent when creating).
struct EditTarget {
    let account: String
    let key: String
    /// The event's own zone, empty for a floating/all-day event.
    let zone: String
    let isRecurring: Bool
    let reminderMinutes: Int32?
    let recurrence: EventRecurrence?
    /// The rule as a sentence's parts, decided by the core, see `recurrenceText`.
    let repeatSummary: RepeatSummary?
    /// The rule as the editor's controls hold it, or `nil` when the core would not open it:
    /// a rule too rich to state, or one whose controls this app does not have.
    let seededRepeat: RepeatDraft?
    /// The occurrence this editor was opened on, as the core resolved it, or empty when it was
    /// opened on the series. Non-empty is what makes Save **ask** which occurrences it meant.
    let occurrence: String
    /// Everyone on the event, organiser first. See `EventAttendeesSection`.
    let attendees: [EventAttendee]
    /// Whether this account organises the meeting and may change who is invited.
    let canEditInvitees: Bool
    /// The video meeting the event has, as the core says the editor opens on it.
    var meeting: EditorMeeting? = nil
    /// The time the meeting had when the editor opened, as the detail gave it; `nil` for an
    /// all-day event. The scheduling assistant draws its own busy period as the meeting itself.
    var original: (start: String, end: String)? = nil
}

/// The arguments a create dispatches.
struct CreateArgs: Equatable {
    let title: String
    let start: String
    let end: String
    let account: String?
    let calendar: String?
    let allDay: Bool
    let timezone: String?
    let notes: String?
    let location: String?
    /// The rule a new event starts with, or `nil` for a one-off.
    let recurrence: SimpleRecurrence?
    /// The people to invite, or `nil` for an appointment. Never an empty list.
    let invitees: [MeetingInvitee]?
    /// The video meeting to put on it, or `nil` for none.
    var meeting: MeetingChange? = nil
}

/// The arguments an edit dispatches.
struct UpdateArgs: Equatable {
    let account: String
    let key: String
    let title: String?
    let start: String?
    let end: String?
    let notes: String?
    let location: String?
    let occurrence: String?
    /// What happens to the repeat rule: `nil` leaves the series alone, `.set` replaces the rule,
    /// `.clear` makes the event a single one. Never sent beside an `occurrence`: a rule belongs
    /// to the series, and the core refuses the pairing.
    let recurrence: RecurrenceChange?
    /// The occurrence `start` and `end` were read from, when this save means the series but the
    /// editor was opened on one occurrence. The core turns the edit into the shift the user made
    /// rather than writing an occurrence's clocks onto the series; without it a rule change from
    /// a later occurrence moves the series' start there and deletes every earlier one.
    let timesFromOccurrence: String?
    /// What changed about who is invited, or `nil` to leave the roster alone. Series only.
    let invitees: MeetingInviteePatch?
    /// What happens to the video meeting, or `nil` to leave it alone. Series only.
    var meeting: MeetingChange? = nil
}

struct EventEditorState: Identifiable {
    /// A fresh identity per open, so `.sheet(item:)` re-presents for each create/edit.
    let id = UUID()
    let editing: EditTarget?
    /// The zone the wall clocks are in, the device's on create, the event's own on edit.
    let zone: String
    var title: String
    var allDay: Bool
    /// `start`/`end` hold the wall clock as a device-calendar `Date`, so a `DatePicker` shows the
    /// numbers the user typed and the components read back unchanged.
    var start: Date
    var end: Date
    var location: String
    var notes: String
    var calendar: CalendarChoice?
    /// What the repeat controls hold, or `nil` for "does not repeat". Seeded from the core and
    /// passed back to it. The `stored` rule it carries is what tells a rule that changed from
    /// one that did not, and what keeps the parts no control here models.
    var repeatDraft: RepeatDraft?
    /// Who is invited, as the controls hold it.
    var roster: InviteeRoster
    /// The person's pick in the Video meeting row; see `EventEditorMeeting.swift`.
    var meeting: MeetingSelection = .none { didSet { meetingChosen = true } }
    /// Whether the person picked in the row. Until they do, a new event's row follows its
    /// calendar's default (docs/conferencing.md, rule 10).
    private(set) var meetingChosen = false

    var isEditing: Bool { editing != nil }

    /// All-day and the calendar are set at create and frozen on edit (the patcher refuses a form or
    /// calendar change), so the toggle and the picker are enabled only when creating.
    var canEditForm: Bool { editing == nil }

    /// Whether the repeat controls are offered at all. An event that does not repeat can always
    /// be given a rule; one that already repeats can only be changed when the core handed over a
    /// draft, which it does not for a rule it could not state in full.
    var canEditRepeat: Bool {
        guard let editing else { return true }
        return !editing.isRecurring || editing.seededRepeat != nil
    }

    /// What this save should send for the repeat rule, or `nil` to leave the series alone.
    ///
    /// The core decides it: a repeat changed and changed back is not a change, and the parts no
    /// control here models are put back by the same call.
    var repeatChange: RecurrenceChange? {
        guard canEditRepeat else { return nil }
        return repeatChangeOf(
            draft: repeatDraft, wasRepeating: editing?.seededRepeat != nil
        )
    }

    /// Whether the invitee controls are offered: on a create, where the chosen calendar's server
    /// sends invitations; on an edit, where this account organises the meeting.
    var canInvite: Bool { editing?.canEditInvitees ?? (calendar?.canInvite == true) }

    /// Who organises the meeting: the organiser's row on an edit, and on a create the account of
    /// the calendar picked, so it follows the picker.
    var organiser: String {
        editing?.attendees.first(where: \.isOrganizer)?.email ?? calendar?.address ?? ""
    }

    /// What a save changes about who is invited, or `nil` to leave the roster alone. The core
    /// decides it from the stored rows and the list.
    var inviteeChange: MeetingInviteePatch? {
        guard let editing, editing.canEditInvitees else { return nil }
        return meetingInviteePatch(attendees: editing.attendees, invitees: roster.invitees)
    }

    /// The invitee field changed; see `InviteeRoster.fieldChanged`.
    mutating func inviteeFieldChanged(_ value: String) {
        roster.fieldChanged(value, organiser: organiser)
    }

    /// Adds the address still being typed; `false` when it cannot be invited. Save calls this
    /// first, so an address typed and not added is not lost, and a refused one stops the save.
    mutating func takeTypedInvitee() -> Bool {
        roster.takeTyped(organiser: organiser)
    }

    /// Whether saving has to ask *This event · All events* first, true exactly when this editor
    /// was opened on one occurrence of a series. Mirrors `CalendarDragState.asksAboutTheSeries`,
    /// because it is the same question about the same thing.
    ///
    /// **A changed repeat, roster or video meeting settles the question**, so it is not put: each
    /// belongs to the series, and one occurrence is an instance of a rule rather than a holder of
    /// one. The controls say so before the user touches them.
    var asksAboutTheSeries: Bool {
        !(editing?.occurrence.isEmpty ?? true) && repeatChange == nil && inviteeChange == nil
            && meetingChange() == nil
    }

    /// Title present, and the interval non-empty (all-day: end day ≥ start day).
    var isValid: Bool {
        guard !title.trimmingCharacters(in: .whitespaces).isEmpty else { return false }
        let cal = Calendar.current
        if allDay {
            return cal.startOfDay(for: end) >= cal.startOfDay(for: start)
        }
        return end > start
    }

    func createArgs() -> CreateArgs {
        if allDay {
            return CreateArgs(
                title: title.trimmingCharacters(in: .whitespaces),
                start: Self.dateOnly(start),
                // The on-screen end day is inclusive; the engine wants the exclusive next day.
                end: Self.dateOnly(Self.nextDay(end)),
                account: calendar?.account,
                calendar: calendar?.id,
                allDay: true,
                timezone: nil,
                notes: notes.isEmpty ? nil : notes,
                location: location.isEmpty ? nil : location,
                recurrence: newRule(),
                invitees: newInvitees(),
                meeting: meetingChange()
            )
        }
        return CreateArgs(
            title: title.trimmingCharacters(in: .whitespaces),
            start: Self.wallClock(start),
            end: Self.wallClock(end),
            account: calendar?.account,
            calendar: calendar?.id,
            allDay: false,
            // A wall clock in the device's zone, so the event is created there, not in UTC.
            timezone: zone.isEmpty ? nil : zone,
            notes: notes.isEmpty ? nil : notes,
            location: location.isEmpty ? nil : location,
            recurrence: newRule(),
            invitees: newInvitees(),
            meeting: meetingChange()
        )
    }

    /// The rule a create sends: whatever the controls hold, as a plain rule rather than one of the
    /// three answers an edit gives.
    private func newRule() -> SimpleRecurrence? {
        guard case .set(let rule) = repeatChange else { return nil }
        return rule
    }

    /// The people a create invites: none on a calendar that cannot, and none is an appointment.
    private func newInvitees() -> [MeetingInvitee]? {
        canInvite && !roster.invitees.isEmpty ? roster.invitees : nil
    }

    /// The payload a Save dispatches.
    ///
    /// `thisOccurrenceOnly` splits an override out of the series instead of rewriting it. Both
    /// edges always travel: an occurrence's own times are not the series', so a single-occurrence
    /// edit that named neither would move it onto the master's clock.
    ///
    /// A save that means the **series** while the editor was opened on one occurrence carries
    /// `timesFromOccurrence` as well, because those same clocks are that occurrence's and not the
    /// series'. The core then applies the user's shift to the series' own clock instead of writing
    /// the occurrence's times onto the master, which would delete every occurrence before it.
    func updateArgs(thisOccurrenceOnly: Bool) -> UpdateArgs {
        let target = editing!
        let startStr = allDay ? Self.dateOnly(start) : Self.wallClock(start)
        let endStr = allDay ? Self.dateOnly(Self.nextDay(end)) : Self.wallClock(end)
        return UpdateArgs(
            account: target.account,
            key: target.key,
            title: title.trimmingCharacters(in: .whitespaces),
            start: startStr,
            end: endStr,
            // Empty clears; a value sets.
            notes: notes,
            location: location,
            occurrence: thisOccurrenceOnly && !target.occurrence.isEmpty ? target.occurrence : nil,
            // A rule belongs to the series, so it never travels with an occurrence. `save()` does
            // not offer that combination, and this is the second place it cannot happen.
            recurrence: thisOccurrenceOnly ? nil : repeatChange,
            timesFromOccurrence: thisOccurrenceOnly ? nil : target.occurrence.isEmpty ? nil : target.occurrence,
            // A roster belongs to the series, as a rule does, and so does a meeting.
            invitees: thisOccurrenceOnly ? nil : inviteeChange,
            meeting: thisOccurrenceOnly ? nil : meetingChange()
        )
    }

    // MARK: - Factories

    /// A fresh editor: start at the next whole hour, one hour long, in the default calendar.
    /// From the "New event" button, `now` is the clock and the editor opens at the next whole hour
    /// for an hour, the sensible default when the user has said nothing about *when*. From a
    /// **drag on the grid** they have said exactly when, so `exact` is set: `now` is the start
    /// verbatim and `minutes` the length, and nothing is rounded on top of a time drawn by hand.
    static func create(
        default defaultCalendar: CalendarChoice?,
        zone: String,
        now: Date,
        minutes: Int = 60,
        exact: Bool = false
    ) -> EventEditorState {
        let cal = Calendar.current
        let inOneHour = cal.date(byAdding: .hour, value: 1, to: now) ?? now
        // Set the time *on the same day*, `date(bySetting:)` would search forward to the *next*
        // minute-zero, which from 10:15 is 11:00, not 10:00.
        let rounded = cal.date(
            bySettingHour: cal.component(.hour, from: inOneHour), minute: 0, second: 0, of: inOneHour
        ) ?? inOneHour
        let start = exact ? now : rounded
        return EventEditorState(
            editing: nil,
            zone: zone,
            title: "",
            allDay: false,
            start: start,
            end: cal.date(byAdding: .minute, value: minutes, to: start) ?? start,
            location: "",
            notes: "",
            calendar: defaultCalendar,
            repeatDraft: nil,
            roster: InviteeRoster(editing: nil)
        )
    }

    /// An editor prefilled from a stored event's detail.
    static func edit(
        _ detail: EventDetail, calendarName: String, meetingChoices: [MeetingOption] = []
    ) -> EventEditorState {
        let start = Self.parseWall(detail.start)
        // The detail's all-day end is exclusive; show the inclusive last day.
        let end = detail.allDay ? Self.previousDay(Self.parseWall(detail.end)) : Self.parseWall(detail.end)
        let target = EditTarget(
            account: detail.account,
            key: detail.key,
            zone: detail.timezone,
            isRecurring: detail.isRecurring,
            reminderMinutes: detail.reminderMinutes,
            recurrence: detail.recurrence,
            repeatSummary: detail.repeatSummary,
            seededRepeat: detail.repeatDraft,
            occurrence: detail.occurrenceStart,
            attendees: detail.attendees,
            canEditInvitees: detail.canEditInvitees,
            meeting: detail.editorMeeting,
            original: detail.allDay ? nil : (detail.start, detail.end)
        )
        return EventEditorState(
            editing: target,
            zone: detail.timezone,
            title: detail.title,
            allDay: detail.allDay,
            start: start,
            end: end,
            location: detail.location ?? "",
            notes: detail.notes ?? "",
            calendar: CalendarChoice(
                account: detail.account, id: detail.calendar, name: calendarName,
                meetingChoices: meetingChoices
            ),
            repeatDraft: detail.repeatDraft,
            roster: InviteeRoster(editing: target),
            meeting: meetingSelection(detail.editorMeeting)
        )
    }

    // MARK: - Wall-clock <-> string, in the device calendar (numbers only; the zone is tracked apart)

    private static let wallFields: Set<Calendar.Component> = [.year, .month, .day, .hour, .minute, .second]

    static func wallClock(_ date: Date) -> String {
        let c = Calendar.current.dateComponents(wallFields, from: date)
        return String(
            format: "%04d-%02d-%02dT%02d:%02d:%02d",
            c.year ?? 0, c.month ?? 0, c.day ?? 0, c.hour ?? 0, c.minute ?? 0, c.second ?? 0
        )
    }

    static func dateOnly(_ date: Date) -> String {
        let c = Calendar.current.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    static func nextDay(_ date: Date) -> Date {
        Calendar.current.date(byAdding: .day, value: 1, to: date) ?? date
    }

    static func previousDay(_ date: Date) -> Date {
        Calendar.current.date(byAdding: .day, value: -1, to: date) ?? date
    }

    /// Parse `YYYY-MM-DDTHH:MM:SS` or a bare `YYYY-MM-DD` into a device-calendar `Date` carrying the
    /// same wall-clock numbers.
    static func parseWall(_ value: String) -> Date {
        let parts = value.split(separator: "T")
        let date = parts.first.map(String.init) ?? value
        let dmy = date.split(separator: "-").compactMap { Int($0) }
        var comps = DateComponents()
        if dmy.count == 3 {
            comps.year = dmy[0]
            comps.month = dmy[1]
            comps.day = dmy[2]
        }
        if parts.count > 1 {
            let hms = parts[1].split(separator: ":").compactMap { Int($0) }
            comps.hour = hms.count > 0 ? hms[0] : 0
            comps.minute = hms.count > 1 ? hms[1] : 0
            comps.second = hms.count > 2 ? hms[2] : 0
        }
        return Calendar.current.date(from: comps) ?? Date()
    }
}

/// A reminder offset, bucketed for display, pure, so a locale quirk can't reach it.
enum ReminderBucket: Equatable {
    case none
    case atStart
    case minutes(Int)
    case hours(Int)
    case days(Int)
}

/// Buckets minutes-before into the coarsest exact unit (a day, an hour, else minutes).
func reminderBucket(_ minutes: Int32?) -> ReminderBucket {
    guard let m = minutes.map(Int.init) else { return .none }
    if m <= 0 { return .atStart }
    if m % 1440 == 0 { return .days(m / 1440) }
    if m % 60 == 0 { return .hours(m / 60) }
    return .minutes(m)
}
