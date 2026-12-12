// The scheduling assistant's full view, for a Mac's window and an iPad's full screen
// (docs/scheduling-assistant.md, rule 14): the time along the top, the people on the left in their
// groups, one timeline to their right scrolling sideways across days, and the summary, the
// suggestions and the legend beneath. Every change goes to the editor through `apply`, so what is
// set here is what the editor saves.

import MailcalBindings
import SwiftUI

struct SchedulingAssistantView: View {
    let model: MailboxModel
    let fields: SchedulingFields
    let apply: (SchedulingEdit) -> Void
    /// Closes the view; `nil` in a window of its own, which has its own close button.
    var done: (() -> Void)?

    @State private var shown: SchedulingShownDays
    @State private var refusal: InviteeCheck?
    /// How far the timeline is scrolled sideways, which its ruler follows.
    @State private var scrolled: CGFloat = 0
    /// The rows' own height, which their scroll view takes no more than, so the footer sits under
    /// them.
    @State private var rowsHeight: CGFloat?

    #if os(macOS)
        private let geometry = SchedulingGeometry(hourWidth: 44)
        private let lineHeight: CGFloat = 40
        private let peopleWidth: CGFloat = 280
    #else
        private let geometry = SchedulingGeometry(hourWidth: 48)
        private let lineHeight: CGFloat = 48
        private let peopleWidth: CGFloat = 300
    #endif

    init(
        model: MailboxModel, fields: SchedulingFields, apply: @escaping (SchedulingEdit) -> Void,
        done: (() -> Void)? = nil
    ) {
        self.model = model
        self.fields = fields
        self.apply = apply
        self.done = done
        _shown = State(initialValue: SchedulingShownDays(first: fields.firstDay))
    }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 0) {
                SchedulingTimeBar(fields: fields, use24Hour: model.use24Hour, apply: apply)
                    .padding(.horizontal)
                    .padding(.vertical, 10)
                Divider()
                content
            }
            .navigationTitle(L10n.scheduling_title())
            #if os(iOS)
                .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                if let done {
                    ToolbarItem(placement: .confirmationAction) {
                        Button(L10n.action_done(), action: done)
                    }
                }
            }
        }
        .recipientSuggestionLayer()
        .onAppear {
            model.sendScheduling(shown.intent)
            model.sendScheduling(.listRooms)
        }
    }

    @ViewBuilder
    private var content: some View {
        if let snapshot = model.scheduling.snapshot {
            if let notOffered = snapshot.notOffered {
                Text(notOffered.text)
                    .foregroundStyle(.secondary)
                    .padding()
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            } else {
                grid(snapshot).layoutPriority(1)
                Divider()
                footer(snapshot).padding()
                Spacer(minLength: 0)
            }
        } else {
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private func grid(_ snapshot: SchedulingSnapshot) -> some View {
        let lines = schedulingLines(snapshot.rows, adds: true)
        return VStack(spacing: 0) {
            // The ruler stays above the people while they scroll.
            HStack(spacing: 0) {
                Color.clear.frame(width: peopleWidth)
                Divider()
                SchedulingTimelineHeader(
                    days: snapshot.days, geometry: geometry, use24Hour: model.use24Hour, offset: scrolled)
            }
            .frame(height: SchedulingTimelineHeader.height)
            ScrollView(.vertical) {
                HStack(alignment: .top, spacing: 0) {
                    SchedulingPeople(
                        snapshot: snapshot, lines: lines, fields: fields, rooms: model.scheduling.rooms,
                        lineHeight: lineHeight, apply: apply, suggestionsFor: model.recipientSuggestions,
                        refused: { refusal = $0 }
                    )
                    .padding(.horizontal, 12)
                    .frame(width: peopleWidth)
                    Divider()
                    SchedulingTimeline(
                        snapshot: snapshot, lines: lines, geometry: geometry, lineHeight: lineHeight,
                        use24Hour: model.use24Hour,
                        move: { apply(schedulingMoved(snapshot.chosen, to: $0, first: firstColumn(snapshot))) },
                        offset: $scrolled, nearEnd: widen, opensOnWorkingDay: true
                    )
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { rowsHeight = $0 }
            }
            .frame(maxHeight: rowsHeight ?? .infinity)
        }
        .onChange(of: snapshot.chosen.startDay) { _, day in
            if shown.follow(chosenDay: day, firstDay: fields.firstDay) {
                model.sendScheduling(shown.intent)
            }
        }
    }

    private func footer(_ snapshot: SchedulingSnapshot) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            SchedulingSummaryLine(everyoneFree: snapshot.everyoneFree)
            if let refusal, let text = inviteeRefusal(refusal) {
                Text(text).font(.footnote).foregroundStyle(.red)
            }
            if let note = schedulingRoomsNote(model.scheduling.rooms) {
                Text(note).font(.footnote).foregroundStyle(.secondary)
            }
            SchedulingSuggestions(snapshot: snapshot, use24Hour: model.use24Hour, apply: apply)
            SchedulingLegend()
        }
    }

    private func firstColumn(_ snapshot: SchedulingSnapshot) -> String {
        snapshot.days.first?.date ?? fields.firstDay
    }

    private func widen() {
        if shown.widen() { model.sendScheduling(shown.intent) }
    }
}

/// The time along the top: start, end, all day and the zone the times are in. A start moved keeps
/// the meeting's length, as the editor's own end follows it.
struct SchedulingTimeBar: View {
    let fields: SchedulingFields
    let use24Hour: Bool
    let apply: (SchedulingEdit) -> Void

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 20) {
                times
                zone
            }
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 20) { times }
                zone
            }
            VStack(alignment: .leading, spacing: 8) {
                times
                zone
            }
        }
        .environment(\.locale, pickerLocale(use24Hour: use24Hour))
    }

    @ViewBuilder
    private var times: some View {
        let components: DatePickerComponents = fields.allDay ? [.date] : [.date, .hourAndMinute]
        DatePicker(L10n.event_start(), selection: startBinding, displayedComponents: components)
            .fixedSize()
        DatePicker(L10n.event_end(), selection: endBinding, displayedComponents: components)
            .fixedSize()
        Toggle(L10n.calendar_all_day(), isOn: Binding(get: { fields.allDay }, set: { apply(.allDay($0)) }))
            .fixedSize()
            .disabled(!fields.canEditAllDay)
    }

    private var zone: some View {
        Label(zoneName, systemImage: "globe")
            .foregroundStyle(.secondary)
            .fixedSize()
    }

    private var startBinding: Binding<Date> {
        Binding(
            get: { fields.start },
            set: { start in
                let end = Calendar.current.date(byAdding: .minute, value: fields.minutes, to: start) ?? start
                apply(.times(start: start, end: end))
            }
        )
    }

    private var endBinding: Binding<Date> {
        Binding(get: { fields.end }, set: { apply(.times(start: fields.start, end: max($0, fields.start))) })
    }

    private var zoneName: String {
        TimeZone(identifier: fields.zone)?.localizedName(for: .generic, locale: L10n.appLocale)
            ?? fields.zone
    }
}
