// A launch whose Keychain cannot be read (docs/boot-sequence.md): it says so and offers Retry, never
// shows the add-an-account screen, which would read as every account having gone, and opens the
// mailbox once the Keychain answers.
//
// The Keychain is refused by launch hooks (docs/debugging.md). `stalwart-stored` keeps the harness
// account in it; the account need not connect, so this needs no harness.

import XCTest

@MainActor
final class LaunchFailureTests: XCTestCase {
    private let message = Filter.textLike("Your stored accounts couldn’t be read")
    /// What a person can do about it, which is said once a Retry has failed too.
    private let wayOut = [
        Filter.textLike("Nothing has been deleted"), .textLike("restart your device"),
        .text("Get help").role("AXLink"),
    ]

    func testAKeychainThatCannotBeReadIsNotAFirstRun() throws {
        try assertRetryRecovers(refusing: "read")
    }

    func testAccountsThatCannotBeListedAreNotAFirstRun() throws {
        try assertRetryRecovers(refusing: "list")
    }

    private func assertRetryRecovers(refusing calls: String) throws {
        let answers = FileManager.default.temporaryDirectory
            .appendingPathComponent("keychain-answers-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: answers) }
        let app = try ShowcaseApp.launch(
            [
                "MAILCAL_DEV_ACCOUNT": "stalwart-stored", "MAILCAL_KEYCHAIN_FAILS": calls,
                "MAILCAL_KEYCHAIN_ANSWERS_ONCE": answers.path,
            ], args: [])
        try app.wait(message, "the launch does not say that the accounts could not be read")
        try assertNoSetup(app)
        for line in wayOut {
            XCTAssertFalse(try app.exists(line), "\(line) came before Retry was tried")
        }

        try app.press(.button("Retry"))
        try app.settle()
        try app.wait(message, "Retry left the failure although the Keychain still does not answer")
        for line in wayOut { try app.wait(line, "a failed Retry does not say what to do") }
        try assertNoSetup(app)

        XCTAssertTrue(FileManager.default.createFile(atPath: answers.path, contents: nil))
        try app.press(.button("Retry"))
        try app.waitGone(message)
        // A store never opened before asks its one question first.
        try app.wait(.role("AXButton"), "Retry did not open the mailbox")
        if try app.exists(.button("Get started")) {
            try app.press(.button("Get started"))
        }
        try ShowcaseApp.showMailbox(app)
        if try !ShowcaseApp.pad || app.exists(.button(ShowcaseApp.folders)) {
            try app.press(.button(ShowcaseApp.folders))
        }
        try app.wait(.textLike("alice@test.local"), "the stored account is not in the mailbox")
    }

    private func assertNoSetup(_ app: App) throws {
        XCTAssertFalse(try app.exists(.button("Get started")), "the welcome screen came up")
        XCTAssertFalse(try app.exists(.role("AXTextField")), "the add-an-account screen came up")
    }
}
