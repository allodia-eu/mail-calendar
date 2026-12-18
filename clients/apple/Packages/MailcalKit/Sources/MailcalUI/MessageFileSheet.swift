// A message opened from a file or an attachment on iPhone and iPad (docs/os-integration.md,
// docs/reading-window.md): the reading view in a sheet over the app, with Done to close it.
//
// It is MessageFileWindow's counterpart; the Mac opens a window instead. Everything it draws is
// `ReadingView`, which hides every action that needs a mailbox because the core says the message
// is from a file.

#if os(iOS)
import MailcalBindings
import SwiftUI

struct MessageFileSheet: View {
    let model: MailboxModel
    let window: MessageFileWindowID
    /// Opens a new message to a person the header names: the app's composer, once this sheet has
    /// gone.
    let onNewMessage: (MailtoPrefill) -> Void

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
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
                        onNewMessage: { link in
                            dismiss()
                            onNewMessage(link)
                        }
                    )
                    .navigationTitle(
                        opened.message.subject.isEmpty
                            ? L10n.mail_no_subject() : opened.message.subject
                    )
                    .navigationBarTitleDisplayMode(.inline)
                } else {
                    // Not a message this session opened: nothing to show, so the sheet goes.
                    Color.clear.onAppear { dismiss() }
                }
            }
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button(L10n.action_done()) { dismiss() }
                }
            }
        }
        // The core drops the message's bytes with the window's body.
        .onDisappear { model.closeReadingWindow(window.id) }
    }
}
#endif
