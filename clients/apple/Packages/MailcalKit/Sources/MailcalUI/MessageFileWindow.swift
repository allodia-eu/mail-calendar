// A message file opened from outside the app, such as a saved `.eml`, in a reading window of its
// own (docs/os-integration.md, docs/reading-window.md).
//
// Everything it draws is `ReadingView`, as a reading window's is. What differs is that no account,
// folder or server is behind the message: the view hides every action that would need one because
// the core says the message is from a file, so the mail handlers here have nothing to do.

#if os(macOS)
import MailcalBindings
import SwiftUI

public struct MessageFileWindow: View {
    private let model: MailboxModel
    private let drafts: DesktopDrafts
    private let window: MessageFileWindowID

    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismiss) private var dismiss
    /// What to say about a composer raised from the header's person menu that could not open.
    @State private var composeOpenFailed: String?

    public init(session: AppSession, window: MessageFileWindowID) {
        self.model = session.model
        self.drafts = session.drafts
        self.window = window
    }

    public var body: some View {
        Group {
            if let opened = model.readingWindows[window.id] {
                ReadingView(
                    model: model,
                    message: opened.message,
                    source: .window(window.id),
                    onReply: {},
                    onReplyAll: {},
                    onForward: {},
                    onArchive: {},
                    onDelete: {},
                    // The header's person menu is the reading view's own: a new message to someone
                    // the file names opens a composer window, as it does from a reading window.
                    onNewMessage: { link in
                        newMessage(
                            ComposePrefill(
                                to: link.to, cc: link.cc, bcc: link.bcc, subject: link.subject,
                                bodyText: link.body, signed: false, account: nil
                            )
                        )
                    }
                )
                .navigationTitle(
                    opened.message.subject.isEmpty
                        ? L10n.mail_no_subject() : opened.message.subject
                )
            } else {
                // Not a file this session opened: nothing to show, so the window goes.
                Color.clear.onAppear { dismiss() }
            }
        }
        .macWindowFrame(minWidth: 520, minHeight: 400)
        .preferredColorScheme(AppearanceMode.colorScheme(model.appearance))
        .alert(
            composeOpenFailed ?? "",
            isPresented: Binding(
                get: { composeOpenFailed != nil },
                set: { if !$0 { composeOpenFailed = nil } }
            )
        ) {
            Button(L10n.action_close(), role: .cancel) {}
        }
        // The core drops the file's bytes with the window's body.
        .onDisappear { model.closeReadingWindow(window.id) }
    }

    private func newMessage(_ prefill: ComposePrefill) {
        let origin = ComposeOrigin.new(account: nil)
        Task { @MainActor in
            guard let context = await model.openComposer(origin, prefill: prefill) else {
                composeOpenFailed = composeOpenFailedMessage(for: origin)
                return
            }
            openWindow(id: DesktopWindow.composer, value: drafts.open(context))
        }
    }
}
#endif
