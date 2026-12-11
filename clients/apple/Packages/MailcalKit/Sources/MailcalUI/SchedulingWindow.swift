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
                    .background(OpensUnfocused())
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
/// Takes back the focus AppKit gives a window's first field as it opens, so the assistant opens with
/// nothing selected: in Start, that focus selects the day the person came to compare.
private struct OpensUnfocused: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { Probe() }
    func updateNSView(_ nsView: NSView, context: Context) {}

    private final class Probe: NSView {
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            // On the next turn: AppKit picks the first field once the window is key.
            DispatchQueue.main.async { [weak self] in self?.window?.makeFirstResponder(nil) }
        }
    }
}
#endif
