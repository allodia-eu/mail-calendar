// The host's half of a message opened from a file (docs/os-integration.md, "Opening a message
// file") or from an attachment (docs/reading-window.md): which URL the file router takes, which
// window a file or an attachment belongs in, and that the window is freed with the rest of the
// reading windows.
//
// The core's half, reading and refusing the bytes and freeing them on close, is pinned in
// `crates/mailcal-app/src/tests_message_file.rs` and `tests_message_attachment.rs`.

import Foundation
import MailcalBindings
import MailcalShareBox
import Testing

@testable import MailcalUI

@Suite @MainActor struct MessageFileTests {
    private let avatar = Avatar(
        initials: "AL",
        light: Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB"),
        dark: Swatch(background: "#4C6EF5", text: "#FFFFFF", border: "#3B5BDB"),
        imagePath: nil
    )

    private func register(_ id: String, in model: MailboxModel) {
        model.readingWindows[id] = DetachedReading(
            message: OpenedMessage(
                account: "", key: id, subject: "Q3 report", from: "Alice <alice@example.test>",
                avatar: avatar, date: "12 September 2026"
            ),
            body: nil
        )
    }

    @Test func theFileRouterTakesAFileAndNothingElse() {
        // `onOpenURL` is shared by three routers, each ignoring the others' URLs.
        let file = URL(fileURLWithPath: "/Users/someone/Downloads/report.eml")
        let link = URL(string: "mailto:someone@test.local?subject=Hello")!
        let appID = "eu.allodia.mailcal"
        let doorbell = ShareHandoff.doorbell(appID: appID)!

        #expect(MessageFileRouting.takes(file))
        #expect(!MessageFileRouting.takes(link))
        #expect(!MessageFileRouting.takes(doorbell))
        #expect(!ShareHandoff.isDoorbell(file, appID: appID))
    }

    @Test func aFileHasOneWindowWhateverPathSpellsIt() {
        let plain = URL(fileURLWithPath: "/Users/someone/Downloads/report.eml")
        let dotted = URL(fileURLWithPath: "/Users/someone/Downloads/./old/../report.eml")
        #expect(MailboxModel.messageFileWindowID(plain) == MailboxModel.messageFileWindowID(dotted))
        #expect(
            MailboxModel.messageFileWindowID(plain)
                != MailboxModel.messageFileWindowID(URL(fileURLWithPath: "/tmp/report.eml"))
        )
        // Never a mailbox message's window, whatever the account and key are called.
        #expect(
            MailboxModel.messageFileWindowID(plain)
                != MailboxModel.readingWindowID(account: "file", key: plain.path)
        )
    }

    @Test func openingAFileAlreadyOpenAnswersItsWindowWithoutReadingAgain() async {
        // The model holds no core here, so a second read would fail: answering the window proves
        // the open never reached the core.
        let model = MailboxModel()
        let url = URL(fileURLWithPath: "/Users/someone/Downloads/report.eml")
        let id = MailboxModel.messageFileWindowID(url)
        register(id, in: model)

        #expect(await model.openMessageFile(url) == .success(id))
        #expect(model.readingWindows.count == 1)
    }

    @Test func aFileThatCannotBeReadOpensNoWindow() async {
        let model = MailboxModel()
        let url = URL(fileURLWithPath: "/Users/someone/Downloads/report.eml")
        #expect(await model.openMessageFile(url) == .failure(.Unreadable))
        #expect(model.readingWindows.isEmpty)
    }

    @Test func aFileWindowIsAMessageFileAndIsFreedOnClose() {
        let model = MailboxModel()
        let id = MailboxModel.messageFileWindowID(URL(fileURLWithPath: "/tmp/report.eml"))
        register(id, in: model)
        #expect(model.readingWindows[id]?.isMessageFile == true)

        model.closeReadingWindow(id)
        #expect(model.readingWindows[id] == nil)
    }

    @Test func eachRefusalHasItsOwnWords() {
        let words = [MessageFileError.TooLarge, .Unreadable, .NotAMessage].map(messageFileRefusalMessage)
        #expect(Set(words).count == 3)
        #expect(words.allSatisfy { !$0.isEmpty })
    }

    @Test func anAttachmentHasOneWindowApartFromEveryOtherMessage() {
        let attachment = MailboxModel.messageAttachmentWindowID(account: "a", key: "k", attachment: 2)
        #expect(attachment == MailboxModel.messageAttachmentWindowID(account: "a", key: "k", attachment: 2))
        #expect(attachment != MailboxModel.messageAttachmentWindowID(account: "a", key: "k", attachment: 3))
        #expect(attachment != MailboxModel.messageAttachmentWindowID(account: "b", key: "k", attachment: 2))
        #expect(attachment != MailboxModel.readingWindowID(account: "a", key: "k"))

        // A message within a message has its own window, apart from the one it is in.
        let nested = MailboxModel.nestedMessageWindowID(in: attachment, attachment: 1)
        #expect(nested != attachment)
        #expect(nested != MailboxModel.nestedMessageWindowID(in: attachment, attachment: 2))
    }

    @Test func openingAnAttachmentAlreadyOpenAnswersItsWindowWithoutFetching() async {
        let model = MailboxModel()
        let row = AttachmentRow(
            id: 2, fileName: "Plans.eml", mediaType: "message/rfc822", size: 120, opensAsMessage: true
        )
        let id = MailboxModel.messageAttachmentWindowID(account: "a", key: "k", attachment: 2)
        register(id, in: model)

        #expect(await model.openMessageAttachment("a", "k", row) == .success(id))
        #expect(model.readingWindows[id]?.isMessageFile == true)
        let nested = await model.openMessageFileAttachment(window: id, row)
        #expect(nested == .failure(.Unreadable))
        #expect(model.readingWindows.count == 1)
    }
}
