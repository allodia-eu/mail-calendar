// The scheduling assistant inside the event editor (docs/scheduling-assistant.md): the session's
// life, which follows the editor's, and what the editor's form shows of it. On an iPhone a summary
// line under the invitees that opens a sheet (rule 15); on an iPad and a Mac a button that opens
// the full view, full screen or in a window of its own (rule 14).

import MailcalBindings
import SwiftUI

#if os(iOS)
    import UIKit
#endif

/// Whether this device draws the phone's summary line and sheet rather than the full view.
@MainActor
var schedulingUsesStrip: Bool {
    #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .phone
    #else
        false
    #endif
}

extension View {
    /// Keeps the scheduling session in step with `editor`: opened while a meeting can be organised
    /// and for the calendar chosen, told every change to the time or the people, and closed with
    /// the editor. Applies what the Mac's assistant window changes.
    func schedulingSession<Editor: EventPeopleEditor>(
        editor: Binding<Editor>, model: MailboxModel?
    ) -> some View {
        modifier(SchedulingSession(editor: editor, model: model))
    }
}

private struct SchedulingSession<Editor: EventPeopleEditor>: ViewModifier {
    @Binding var editor: Editor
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
struct SchedulingEditorSection<Editor: EventPeopleEditor>: View {
    @Binding var editor: Editor
    let model: MailboxModel

    @State private var fullScreen = false
    @State private var sheet = false
    #if os(macOS)
        @Environment(\.openWindow) private var openWindow
    #endif

    var body: some View {
        // On a phone, only while there is someone besides the organiser to ask.
        if editor.schedulingOpen != nil, !schedulingUsesStrip || !editor.schedulingFields.invited.isEmpty {
            Section {
                if let notOffered = model.scheduling.snapshot?.notOffered {
                    Text(notOffered.text).font(.footnote).foregroundStyle(.secondary)
                } else if schedulingUsesStrip {
                    SchedulingFindTimeButton(snapshot: model.scheduling.snapshot) { sheet = true }
                } else {
                    Button(L10n.scheduling_title(), systemImage: "calendar.badge.clock", action: show)
                        .accessibilityIdentifier("scheduling-open")
                }
            }
            .sheet(isPresented: $sheet) {
                SchedulingSheet(
                    model: model, fields: editor.schedulingFields, apply: { editor.apply($0) },
                    done: { sheet = false }
                )
                .presentationDetents([.medium, .large])
                // Opaque, as the timeline's own backings are (the pinned day heading, an unknown
                // row's reason): on the default glass each showed as a patch.
                .presentationBackground(.background)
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
