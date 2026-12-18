// A message file the system hands the app, such as a `.eml` double-clicked in Finder, opened with
// Open With, or opened in the app from Files or a share sheet on iPhone and iPad
// (docs/os-integration.md): it opens read-only, in a reading window of its own on the Mac and in a
// sheet on iPhone and iPad.

import MailcalBindings
import SwiftUI

/// Takes the file URLs `onOpenURL` delivers and opens each as a message, beside `MailLinkRouting`
/// and `ShareRouting`, which ignore a file URL as this ignores theirs.
///
/// A file that arrives at a cold launch, before the core is open (docs/boot-sequence.md), waits
/// here and opens once it is. A refusal is worded here, from the core's reason.
struct MessageFileRouting: ViewModifier {
    let model: MailboxModel
    /// Opens the app's composer for a new message to a person the header names (iPhone and iPad;
    /// the Mac's window opens its own).
    var onNewMessage: (MailtoPrefill) -> Void = { _ in }

    #if os(macOS)
    @Environment(\.openWindow) private var openWindow
    #else
    /// The file shown over the app.
    @State private var presented: MessageFileWindowID?
    #endif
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
            #if os(iOS)
            .sheet(item: $presented) { window in
                MessageFileSheet(model: model, window: window, onNewMessage: onNewMessage)
            }
            #endif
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
                #if os(macOS)
                openWindow(id: DesktopWindow.messageFile, value: MessageFileWindowID(id: id))
                #else
                presented = MessageFileWindowID(id: id)
                #endif
            case .failure(let reason):
                refusal = messageFileRefusalMessage(reason)
            }
        }
    }
}
