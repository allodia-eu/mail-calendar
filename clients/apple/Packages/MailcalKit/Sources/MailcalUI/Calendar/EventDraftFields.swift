// The controls the flyout and the editor window share, each a view of the core's draft
// (docs/event-editor.md): the calendar the event goes on, the day and times typed or picked from the
// core's lists, and the video meeting row. A control sends its change and draws what the view says.

#if os(macOS)
import MailcalBindings
import SwiftUI

/// The calendar: a dot in its colour, the account's address over the calendar's name, and on a
/// new event a menu of the others.
struct EventCalendarHeader: View {
    @Binding var editor: EventDraftEditor

    @Environment(\.colorScheme) private var scheme

    var body: some View {
        if editor.view.canChangeCalendar {
            Menu {
                ForEach(Array(editor.draft.calendars.enumerated()), id: \.offset) { index, calendar in
                    Button(calendarLabel(calendar)) { editor.send(.calendar(index: UInt32(index))) }
                }
            } label: {
                label
            }
            .menuStyle(.button)
            .buttonStyle(.borderless)
            .fixedSize()
            .accessibilityLabel(L10n.event_pick_calendar())
            .accessibilityIdentifier("event-calendar")
        } else {
            label
        }
    }

    private var label: some View {
        HStack(spacing: 10) {
            Circle()
                .fill(parseHexColor(
                    editor.view.calendar.swatchOrFallback(dark: scheme == .dark).background
                ))
                .frame(width: 12, height: 12)
            VStack(alignment: .leading, spacing: 0) {
                Text(editor.view.calendar?.accountAddress ?? "").font(.headline)
                Text(editor.view.calendar?.name ?? "").font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    /// A calendar as the menu names it: its account's address too while the core names them.
    private func calendarLabel(_ calendar: CalendarRow) -> String {
        editor.draft.named ? "\(calendar.accountAddress) · \(calendar.name)" : calendar.name
    }
}

/// The day and times: the start's day and time, "to", the end's time with how long the event would
/// last, the end's day where the event spans days (always in the window), and All day.
struct EventTimeRow: View {
    @Binding var editor: EventDraftEditor
    let use24Hour: Bool
    /// The window shows the end's day always; the flyout only where the event spans days.
    var alwaysShowsEndDay = false

    var body: some View {
        let view = editor.view
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                DatePicker(
                    L10n.event_start(),
                    selection: Binding(get: { editor.startDay }, set: { editor.setStartDay($0) }),
                    displayedComponents: .date
                )
                .labelsHidden()
                .accessibilityIdentifier("event-start-day")
                if !view.allDay {
                    startTime(view)
                    Text(L10n.event_time_to()).foregroundStyle(.secondary)
                    endTime(view)
                }
                if alwaysShowsEndDay || view.spansDays || view.allDay {
                    if view.allDay { Text(L10n.event_time_to()).foregroundStyle(.secondary) }
                    DatePicker(
                        L10n.event_end(),
                        selection: Binding(get: { editor.endDay }, set: { editor.setEndDay($0) }),
                        displayedComponents: .date
                    )
                    .labelsHidden()
                    .accessibilityIdentifier("event-end-day")
                }
            }
            // The day pickers; the times are fields of their own that format themselves.
            .environment(\.locale, L10n.appLocale)
            // An edit writes times in the stored event's form, so only a new event offers it.
            if view.offersAllDay {
                Toggle(
                    L10n.calendar_all_day(),
                    isOn: Binding(get: { editor.view.allDay }, set: { editor.send(.allDay(allDay: $0)) })
                )
                .toggleStyle(.checkbox)
                .accessibilityIdentifier("event-all-day")
            }
        }
    }

    /// The start: any time typed, or one of the core's half hours.
    private func startTime(_ view: EventDraftView) -> some View {
        EventTimeField(
            shown: clockTime(Int(view.startMinutes), use24Hour: use24Hour),
            items: view.startChoices.map { clockTime(Int($0.minutes), use24Hour: use24Hour) },
            label: L10n.event_start(),
            id: "event-start-time",
            picked: { editor.send(.startTime(minutes: view.startChoices[$0].minutes)) },
            typed: { editor.send(.startTime(minutes: $0)) }
        )
    }

    /// The end: any time typed, or an entry of the core's list with how long the event would last
    /// beside it; the field itself shows the time alone.
    private func endTime(_ view: EventDraftView) -> some View {
        EventTimeField(
            shown: clockTime(Int(view.endMinutes), use24Hour: use24Hour),
            items: view.endChoices.map(endLabel),
            label: L10n.event_end(),
            id: "event-end-time",
            picked: { index in
                if let minutes = view.endChoices[index].durationMinutes {
                    editor.send(.endAfter(minutes: minutes))
                }
            },
            typed: { editor.send(.endTime(minutes: $0)) }
        )
    }

    private func endLabel(_ choice: EventTimeChoice) -> String {
        let time = clockTime(Int(choice.minutes), use24Hour: use24Hour)
        guard let minutes = choice.durationMinutes else { return time }
        return "\(time) (\(eventDuration(minutes)))"
    }
}

/// The video meeting row (docs/conferencing.md, rules 9 to 14): the core's entries, and whether the
/// link is made when the event is saved.
struct EventMeetingPicker: View {
    @Binding var editor: EventDraftEditor

    var body: some View {
        if let row = editor.view.meeting {
            VStack(alignment: .leading, spacing: 4) {
                Picker(
                    L10n.event_video_meeting(),
                    selection: Binding(
                        get: { Int(row.selected) },
                        set: { editor.send(.meeting(pick: row.options[$0].pick)) }
                    )
                ) {
                    ForEach(Array(row.options.enumerated()), id: \.offset) { index, option in
                        Text(meetingLabel(option)).tag(index)
                    }
                }
                .accessibilityIdentifier("event-meeting")
                if row.announces {
                    Text(L10n.event_meeting_added_on_save())
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
    }

    private func meetingLabel(_ option: EventDraftMeetingOption) -> String {
        guard let name = option.name else {
            return option.pick == .none ? L10n.event_meeting_none() : L10n.event_video_meeting()
        }
        return option.through.map { L10n.event_meeting_through(service: name, account: $0) } ?? name
    }
}

/// A row of the form: a dim glyph in a fixed column, then its content. The glyph sits on the first
/// line of text, or for a box with no text line of its own (the notes) level with its top, `topInset`
/// below it.
struct EventIconRow<Content: View>: View {
    let systemImage: String
    var topInset: CGFloat?
    @ViewBuilder let content: Content

    var body: some View {
        HStack(alignment: topInset == nil ? .firstTextBaseline : .top, spacing: 10) {
            Image(systemName: systemImage)
                .foregroundStyle(.secondary)
                .frame(width: 18)
                .padding(.top, topInset ?? 0)
                .accessibilityHidden(true)
            content.frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}
#endif
