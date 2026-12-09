// The scheduling assistant in a window of its own on a Mac (docs/scheduling-assistant.md, rule 14):
// the editor is a sheet, and a sheet cannot hold the timeline. The window draws what the editor last
// sent and asks the editor for each change, so the editor stays the one holder of the event.

#if os(macOS)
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
            } else {
                // No editor open: nothing to schedule.
                Color.clear.onAppear { dismiss() }
            }
        }
        .macWindowFrame(minWidth: 900, minHeight: 560)
        // As in ReadingWindow.swift: a window of its own applies the app's appearance itself.
        .preferredColorScheme(AppearanceMode.colorScheme(model.appearance))
    }
}
#endif
