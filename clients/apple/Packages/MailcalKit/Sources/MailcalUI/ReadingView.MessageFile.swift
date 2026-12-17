// What the reading view does differently for a message file opened from outside the app, such as a
// saved `.eml` (docs/os-integration.md): its attachments are decoded from the file the core holds
// for the window, and it offers no action that needs an account (docs/reading-actions.md). The core
// says which a message is (`ReadingSnapshot.fromFile`); this file only follows it.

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
}
