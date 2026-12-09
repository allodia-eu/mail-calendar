// The scheduling assistant inside the event editor (docs/scheduling-assistant.md): the session's
// life, which follows the editor's, and what the editor's form shows of it. On an iPhone a strip
// under the invitees (rule 15); on an iPad and a Mac a button that opens the full view, full screen
// or in a window of its own (rule 14).

import MailcalBindings
import SwiftUI

#if os(iOS)
    import UIKit
#endif

/// Whether this device draws the phone's strip rather than the full view.
@MainActor
var schedulingUsesStrip: Bool {
    #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .phone
    #else
        false
    #endif
}

/// The colour of the form's cell the strip sits on. What the timeline draws over its own content
/// (the pinned day heading, the backing of an unknown reason) is filled with it.
private var stripSurface: Color {
    #if os(iOS)
        Color(uiColor: .secondarySystemGroupedBackground)
    #else
        Color(nsColor: .controlBackgroundColor)
    #endif
}

extension View {
    /// Keeps the scheduling session in step with `editor`: opened while a meeting can be organised
    /// and for the calendar chosen, told every change to the time or the people, and closed with
    /// the editor. Applies what the Mac's assistant window changes.
    func schedulingSession(editor: Binding<EventEditorState>, model: MailboxModel?) -> some View {
        modifier(SchedulingSession(editor: editor, model: model))
    }
}

private struct SchedulingSession: ViewModifier {
    @Binding var editor: EventEditorState
    let model: MailboxModel?

    #if os(macOS)
        @Environment(\.dismissWindow) private var dismissWindow
    #endif

    func body(content: Content) -> some View {
        content
            .onAppear { open() }
            .onChange(of: editor.schedulingOpen) { open() }
            .onChange(of: editor.schedulingFields) { _, fields in
                if editor.schedulingOpen != nil { model?.schedulingChanged(fields) }
            }
            .onChange(of: model?.scheduling.request) { _, request in
                if let request { editor.apply(request.edit) }
            }
            .onDisappear {
                model?.schedulingClosed()
                #if os(macOS)
                    dismissWindow(id: DesktopWindow.scheduling)
                #endif
            }
    }

    /// A new session for the calendar chosen, or none where no meeting can be organised.
    private func open() {
        guard let model else { return }
        if let open = editor.schedulingOpen {
            model.schedulingOpened(open, fields: editor.schedulingFields)
        } else if model.scheduling.fields != nil {
            model.schedulingClosed()
        }
    }
}

/// What the editor's form shows of the assistant.
struct SchedulingEditorSection: View {
    @Binding var editor: EventEditorState
    let model: MailboxModel

    @State private var fullScreen = false
    #if os(macOS)
        @Environment(\.openWindow) private var openWindow
    #endif

    var body: some View {
        if editor.schedulingOpen != nil {
            Section {
                if let notOffered = model.scheduling.snapshot?.notOffered {
                    Text(notOffered.text).font(.footnote).foregroundStyle(.secondary)
                } else if schedulingUsesStrip {
                    SchedulingStrip(model: model, fields: editor.schedulingFields) { editor.apply($0) }
                } else {
                    Button(L10n.scheduling_title(), systemImage: "calendar.badge.clock", action: show)
                        .accessibilityIdentifier("scheduling-open")
                }
            } header: {
                if schedulingUsesStrip { Text(L10n.scheduling_title()) }
            }
            #if os(iOS)
                .fullScreenCover(isPresented: $fullScreen) {
                    SchedulingAssistantView(
                        model: model, fields: editor.schedulingFields, apply: { editor.apply($0) },
                        done: { fullScreen = false }
                    )
                }
            #endif
        }
    }

    private func show() {
        #if os(macOS)
            openWindow(id: DesktopWindow.scheduling)
        #else
            fullScreen = true
        #endif
    }
}

/// The phone's strip: the event's day around the chosen time, one line per person, and the
/// summary and suggestions under it (rule 15).
struct SchedulingStrip: View {
    let model: MailboxModel
    let fields: SchedulingFields
    let apply: (SchedulingEdit) -> Void

    private let geometry = SchedulingGeometry(hourWidth: 56)
    private let lineHeight: CGFloat = 40
    /// How far the strip's timeline is scrolled sideways, which its ruler follows.
    @State private var scrolled: CGFloat = 0

    var body: some View {
        Group {
            if let snapshot = model.scheduling.snapshot, !snapshot.rows.isEmpty {
                strip(snapshot)
            } else {
                ProgressView().frame(maxWidth: .infinity)
            }
        }
        .onAppear { showDay() }
        .onChange(of: fields.firstDay) { showDay() }
    }

    private func strip(_ snapshot: SchedulingSnapshot) -> some View {
        let lines = schedulingLines(snapshot.rows, adds: false)
        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 0) {
                VStack(spacing: 0) {
                    ForEach(lines, id: \.self) { line in
                        if case .person(let index) = line {
                            SchedulingRowMark(row: snapshot.rows[index], diameter: 28)
                                .frame(height: lineHeight)
                                .accessibilityElement()
                                .accessibilityLabel(
                                    [snapshot.rows[index].shown, snapshot.rows[index].group.title]
                                        .joined(separator: ", ")
                                )
                        }
                    }
                }
                .padding(.top, SchedulingTimelineHeader.height)
                .padding(.trailing, 8)
                VStack(spacing: 0) {
                    SchedulingTimelineHeader(
                        days: snapshot.days, geometry: geometry, use24Hour: model.use24Hour, offset: scrolled)
                    SchedulingTimeline(
                        snapshot: snapshot, lines: lines, geometry: geometry, lineHeight: lineHeight,
                        use24Hour: model.use24Hour, move: nil, offset: $scrolled
                    )
                    .frame(height: lineHeight * CGFloat(lines.count))
                }
                .backgroundStyle(stripSurface)
            }
            unknownNotes(snapshot)
            SchedulingSummaryLine(everyoneFree: snapshot.everyoneFree)
            SchedulingSuggestions(snapshot: snapshot, use24Hour: model.use24Hour, wrap: true, apply: apply)
        }
        .padding(.vertical, 4)
    }

    /// Who could not be checked and why, and whether anybody is still being asked: the strip has
    /// no room for names beside the timeline.
    @ViewBuilder
    private func unknownNotes(_ snapshot: SchedulingSnapshot) -> some View {
        let unknown = snapshot.rows.filter { $0.note != nil }
        let asking = snapshot.rows.lazy.compactMap { row -> ControlState? in
            if case .loading(let control) = row.state { return control }
            return nil
        }.first
        VStack(alignment: .leading, spacing: 2) {
            ForEach(unknown, id: \.address) { row in
                Text("\(row.shown): \(row.note ?? "")").font(.footnote).foregroundStyle(.secondary)
            }
            if let asking {
                ControlRunningNote(control: asking, title: L10n.scheduling_loading())
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private func showDay() {
        model.sendScheduling(.showDays(first: fields.firstDay, count: 1))
    }
}
