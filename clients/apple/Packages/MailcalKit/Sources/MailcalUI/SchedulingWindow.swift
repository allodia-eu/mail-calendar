// The scheduling assistant in a window of its own on a Mac (docs/scheduling-assistant.md, rule 14),
// beside the event editor's window. The window draws what the editor last sent and asks the editor
// for each change, so the editor stays the one holder of the event.

#if os(macOS)
import AppKit
import MailcalBindings
import SwiftUI

public struct SchedulingWindow: View {
    private let model: MailboxModel

    @Environment(\.dismiss) private var dismiss

    public init(session: AppSession) {
        self.model = session.model
    }

    public var body: some View {
        Group {
            if let fields = model.scheduling.fields {
                SchedulingAssistantView(model: model, fields: fields, apply: model.requestSchedulingEdit)
                    .opensWithoutFocus()
                    .onAppear(perform: sizeForShowcase)
            } else {
                // No editor open: nothing to schedule.
                Color.clear.onAppear { dismiss() }
            }
        }
        .macWindowFrame(minWidth: 900, minHeight: 560)
        // As in ReadingWindow.swift: a window of its own applies the app's appearance itself.
        .preferredColorScheme(AppearanceMode.colorScheme(model.appearance))
    }

    /// The scheduling screenshot photographs this window, so it takes the store's frame. A beat
    /// later, as the main window does, once AppKit has placed it.
    private func sizeForShowcase() {
        guard ShowcaseMode.opensAssistant else { return }
        let title = L10n.scheduling_title()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            guard let window = NSApplication.shared.windows.first(where: { $0.isVisible && $0.title == title })
            else { return }
            ShowcaseMode.sizeForStore(window)
        }
    }
}
#endif
