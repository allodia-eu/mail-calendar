// The model's half of a message file opened from outside the app, such as a saved `.eml`
// (docs/os-integration.md): asking the core to read it into a reading window's slot, and saving its
// attachments. The window is a reading window (MailcalModel.ReadingWindows.swift), registered in
// the same map, so the reload and close paths cover it unchanged.

import Foundation
import MailcalBindings

extension MailboxModel {
    /// The core reader id for a message file's window: its standardised path, so opening the same
    /// file again reaches the window that is already up. The prefix keeps it apart from a mailbox
    /// message's `account/key`.
    static func messageFileWindowID(_ url: URL) -> String {
        "file:" + url.standardizedFileURL.path
    }

    /// Opens the message file at `url` in a reading window of its own and answers that window's
    /// id, or the refusal the core gave. A file already open answers its window's id unchanged.
    ///
    /// The core reads the file off the main actor, inside the security scope the system granted
    /// the app for `url`, so the sandboxed build can read a file the person opened from anywhere.
    func openMessageFile(_ url: URL) async -> Result<String, MessageFileError> {
        let id = Self.messageFileWindowID(url)
        if readingWindows[id] != nil { return .success(id) }
        guard let app else { return .failure(.Unreadable) }
        let opened: Result<ReadingSnapshot, MessageFileError> = await Task.detached {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            do {
                try app.openMessageFile(window: id, path: url.path)
                return .success(app.readingWindowView(window: id))
            } catch let error as MessageFileError {
                return .failure(error)
            } catch {
                return .failure(.Unreadable)
            }
        }.value
        switch opened {
        case .success(let body):
            readingWindows[id] = DetachedReading(
                message: OpenedMessage(
                    account: "", key: id, subject: body.subject, from: body.from,
                    avatar: body.avatar, date: body.date
                ),
                body: body
            )
            return .success(id)
        case .failure(let refusal):
            return .failure(refusal)
        }
    }

    /// Saves one attachment of the message file `window` shows. Off the main actor, like
    /// `saveAttachment`.
    func saveMessageFileAttachment(window: String, _ attachment: AttachmentRow, to url: URL) async -> Bool {
        guard let app else { return false }
        return await Task.detached {
            do {
                try app.saveMessageFileAttachment(
                    window: window, attachmentId: attachment.id, destinationPath: url.path
                )
                return true
            } catch {
                print("[Mailcal] attachment save failed: \(type(of: error))")
                return false
            }
        }.value
    }

    /// Saves every attachment of the message file `window` shows into `directory`, named as a
    /// mailbox message's are. Off the main actor, like `saveAllAttachments`.
    func saveAllMessageFileAttachments(window: String, to directory: URL) async -> [URL]? {
        guard let app else { return nil }
        return await Task.detached {
            do {
                return try app.saveAllMessageFileAttachments(window: window, directoryPath: directory.path)
                    .map { URL(fileURLWithPath: $0) }
            } catch {
                print("[Mailcal] save all attachments failed: \(type(of: error))")
                return nil
            }
        }.value
    }
}

/// The words for a message file that did not open.
func messageFileRefusalMessage(_ refusal: MessageFileError) -> String {
    switch refusal {
    case .TooLarge: L10n.message_file_too_large()
    case .Unreadable: L10n.message_file_unreadable()
    case .NotAMessage: L10n.message_file_not_a_message()
    }
}
