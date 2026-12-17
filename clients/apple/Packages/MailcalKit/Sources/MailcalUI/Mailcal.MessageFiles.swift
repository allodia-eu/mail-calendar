// A message file the system hands the app, such as a `.eml` double-clicked in Finder or opened
// with Open With (docs/os-integration.md): it opens read-only in a reading window of its own.
//
// macOS only. The app declares the document type on macOS alone (project.yml), so no other platform
// is ever handed one.

#if os(macOS)
import MailcalBindings
import SwiftUI

/// Takes the file URLs `onOpenURL` delivers and opens each in a message-file window, beside
/// `MailLinkRouting` and `ShareRouting`, which ignore a file URL as this ignores theirs.
///
/// A file that arrives at a cold launch, before the core is open (docs/boot-sequence.md), waits
/// here and opens once it is. A refusal is worded here, from the core's reason.
struct MessageFileRouting: ViewModifier {
    let model: MailboxModel

    @Environment(\.openWindow) private var openWindow
    /// Files handed over before the core was open.
    @State private var waiting: [URL] = []
    /// What to say about a file that did not open.
    @State private var refusal: String?

    func body(content: Content) -> some View {
        content
            .onOpenURL { url in
                guard Self.takes(url) else { return }
                open(url)
            }
            .onChange(of: model.app != nil) { _, ready in
                guard ready else { return }
                let files = waiting
                waiting = []
                files.forEach(open)
            }
            .alert(
                refusal ?? "",
                isPresented: Binding(
                    get: { refusal != nil },
                    set: { if !$0 { refusal = nil } }
                )
            ) {
                Button(L10n.action_close(), role: .cancel) {}
            }
    }

    /// Whether `url` is this router's: a file. A `mailto:` link and the Share Extension's doorbell
    /// never are.
    static func takes(_ url: URL) -> Bool {
        url.isFileURL
    }

    private func open(_ url: URL) {
        guard model.app != nil else {
            waiting.append(url)
            return
        }
        Task { @MainActor in
            switch await model.openMessageFile(url) {
            case .success(let id):
                openWindow(id: DesktopWindow.messageFile, value: MessageFileWindowID(id: id))
            case .failure(let reason):
                refusal = messageFileRefusalMessage(reason)
            }
        }
    }
}
#endif
