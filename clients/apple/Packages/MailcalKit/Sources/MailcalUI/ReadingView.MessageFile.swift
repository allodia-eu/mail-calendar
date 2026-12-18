// What the reading view does differently for a message opened from a file, such as a saved `.eml`
// (docs/os-integration.md), or from an attachment: its attachments are decoded from the bytes the
// core holds for the window, and it offers no action that needs an account
// (docs/reading-actions.md). The core says which a message is (`ReadingSnapshot.fromFile`) and
// which attachment is a message (`AttachmentRow.opensAsMessage`); this file only follows them.

import MailcalBindings
import SwiftUI

extension ReadingView {
    /// Whether this message is a file rather than a message in a mailbox.
    var isFromFile: Bool { bodySnapshot?.fromFile ?? false }

    /// Saves one attachment from wherever this message came from.
    func saveAttachment(_ attachment: AttachmentRow, to url: URL) async -> Bool {
        if isFromFile {
            return await model.saveMessageFileAttachment(window: message.key, attachment, to: url)
        }
        return await model.saveAttachment(message.account, message.key, attachment, to: url)
    }

    /// Saves every attachment from wherever this message came from.
    func saveAllAttachments(to directory: URL) async -> [URL]? {
        if isFromFile {
            return await model.saveAllMessageFileAttachments(window: message.key, to: directory)
        }
        return await model.saveAllAttachments(message.account, message.key, to: directory)
    }

    /// Opens an attachment that is a message, such as a forwarded message or a `.eml` someone sent,
    /// as a message of its own: a window on the Mac, a sheet on iPhone and iPad. A refusal is said
    /// in the attachment bar, as a failed open is.
    func openAsMessage(_ attachment: AttachmentRow) {
        guard !openingIDs.contains(attachment.id) else { return }
        attachmentError = nil
        openingIDs.insert(attachment.id)
        Task { @MainActor in
            defer { openingIDs.remove(attachment.id) }
            let opened = isFromFile
                ? await model.openMessageFileAttachment(window: message.key, attachment)
                : await model.openMessageAttachment(message.account, message.key, attachment)
            switch opened {
            case .success(let id):
                #if os(macOS)
                openWindow(id: DesktopWindow.messageFile, value: MessageFileWindowID(id: id))
                #else
                presentedMessage = MessageFileWindowID(id: id)
                #endif
            case .failure(let refusal):
                attachmentError = messageFileRefusalMessage(refusal)
            }
        }
    }
}
