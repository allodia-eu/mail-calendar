// A saved message the system hands the app, and a message attached to it, open read-only in a
// sheet on iPhone and iPad (`docs/os-integration.md`, "Opening a message file";
// `docs/reading-window.md`, "A message from a file").
//
// The runner and the app share the Mac's filesystem, so a file the runner writes is one the
// system can hand the app, as Files would.

import XCTest

@MainActor
final class MessageFileSheetTests: XCTestCase {
    /// A forward carrying the message it forwards, as `message/rfc822`.
    private static let forward = """
        From: Kim <kim@test.local>\r
        To: alice@test.local\r
        Date: Thu, 17 Dec 2026 10:00:00 +0000\r
        Subject: Fwd: Quarterly plans\r
        Content-Type: multipart/mixed; boundary="m"\r
        \r
        --m\r
        Content-Type: text/plain; charset=utf-8\r
        \r
        See the attached message.\r
        --m\r
        Content-Type: message/rfc822\r
        Content-Disposition: attachment; filename="Quarterly plans.eml"\r
        \r
        From: Sam <sam@test.local>\r
        Date: Tue, 01 Dec 2026 09:30:00 +0000\r
        Subject: Quarterly plans\r
        \r
        Here are the plans for next quarter.\r
        --m--\r

        """

    /// The file opens over the mailbox with Done, Print and its attachment, and nothing that needs
    /// a mailbox; its attached message opens over it the same way.
    func testASavedMessageAndTheMessageItCarriesOpenInSheets() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("forward.eml")
        try Data(Self.forward.utf8).write(to: url)

        // The system's open, as Files gives it: handed to the running app, not a relaunch.
        XCUIDevice.shared.system.open(url)

        // iOS picks the app, and a build under another brand on the same simulator claims `.eml` too.
        try app.wait(
            .text("Fwd: Quarterly plans"),
            "the file did not open here; uninstall any other brand's build from this simulator")
        try app.wait(.button("Done"), "the sheet has no Done")
        for mailboxOnly in ["Archive", "Delete", "Reply", "More ways to reply"] {
            XCTAssertFalse(try app.exists(.button(mailboxOnly)), "\(mailboxOnly) is offered for a file")
        }
        try app.press(.button("More actions"), "the file has no More menu")
        let print = try app.wait(.button("Print…"), "Print is not offered for a file")
        XCTAssertFalse(try app.exists(.button("Save as .eml")), "Save as .eml is offered for a file")
        try app.escape(from: print)
        try app.waitGone(.button("Print…"), "the menu did not close")

        try app.press(.button("Open"), "the attached message has no Open")
        try app.wait(.textLike("Here are the plans"), "the attached message did not open")
    }
}
