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
        .text("Get help").role("AXLink"), .button("Remove stored accounts…"),
    ]
    private let removal = Filter.button("Remove stored accounts…")
    /// The confirmation's words, which name what goes with the accounts.
    private let confirmation = Filter.textLike("All accounts this app stored on this device are removed")

    private let refusedRemoval = Filter.textLike("The stored accounts couldn’t be removed")

    func testAKeychainThatCannotBeReadIsNotAFirstRun() throws {
        try assertRetryRecovers(refusing: "read")
    }

    func testAccountsThatCannotBeListedAreNotAFirstRun() throws {
        try assertRetryRecovers(refusing: "list")
    }

    func testCancellingTheRemovalKeepsTheAccounts() throws {
        let answers = answersFile()
        defer { try? FileManager.default.removeItem(at: answers) }
        let app = try launch(refusing: "read", until: answers)
        try askToRemove(app)
        try app.press(.button("Cancel"))
        try app.waitGone(confirmation)
        try app.wait(message, "Cancel left the failure")

        XCTAssertTrue(FileManager.default.createFile(atPath: answers.path, contents: nil))
        try app.press(.button("Retry"))
        try assertMailboxOpens(app)
    }

    /// Reads stay refused, so setup can only come up when there is no item left to read.
    func testRemovingTheAccountsLeadsToSetup() throws {
        let app = try launch(refusing: "read")
        try askToRemove(app)
        try app.press(.button("Remove"))
        try app.waitGone(message)
        try app.wait(.role("AXButton"), "nothing came up after the removal")
        if try app.exists(.button("Get started")) {
            try app.press(.button("Get started"))
        }
        try app.wait(.role("AXTextField"), "the removal did not end on the add-an-account screen")
    }

    func testARefusedRemovalSaysSoAndKeepsRetry() throws {
        let answers = answersFile()
        defer { try? FileManager.default.removeItem(at: answers) }
        let app = try launch(refusing: "read,delete", until: answers)
        try askToRemove(app)
        try app.press(.button("Remove"))
        try app.wait(refusedRemoval, "a refused removal is not said")
        try app.wait(message, "a refused removal left the failure")
        try assertNoSetup(app)

        XCTAssertTrue(FileManager.default.createFile(atPath: answers.path, contents: nil))
        try app.press(.button("Retry"))
        try assertMailboxOpens(app)
    }

    /// At a large text size the page is several screens long: what is new must be on the first.
    func testAtALargeTextSizeEachFailureIsReadFromItsFirstLine() throws {
        let app = try launch(refusing: "read,delete", textSize: "AccessibilityXXL")
        try app.wait(message)
        try app.press(.button("Retry"))
        try app.wait(.textLike("Nothing has been deleted"), "the hint is not on the first screen")
        try assertOnScreen(message, in: app)

        for _ in 0..<8 where try !app.exists(removal) {
            app.input.swipeUp()
            try app.settle()
        }
        try app.press(removal)
        try app.press(.button("Remove"))
        try app.wait(refusedRemoval, "a refused removal is not on the first screen")
        try assertOnScreen(message, in: app)
    }

    private func assertOnScreen(_ filter: Filter, in app: App) throws {
        try app.settle()
        let top = try app.query(filter).first?.frame?.minY
        XCTAssertGreaterThan(try XCTUnwrap(top, "\(filter) is not on screen"), 0)
    }

    /// Fails a Retry, which is what the removal is offered after, and asks for it.
    private func askToRemove(_ app: App) throws {
        try app.wait(message, "the launch does not say that the accounts could not be read")
        XCTAssertFalse(try app.exists(removal), "the removal came before Retry was tried")
        try app.press(.button("Retry"))
        try app.wait(removal, "a failed Retry does not offer the removal")
        try app.press(removal)
        try app.wait(confirmation, "the accounts would be removed without asking")
    }

    private func answersFile() -> URL {
        FileManager.default.temporaryDirectory
            .appendingPathComponent("keychain-answers-\(UUID().uuidString)")
    }

    private func launch(
        refusing calls: String, until answers: URL? = nil, textSize: String = "L"
    ) throws -> App {
        var environment = [
            "MAILCAL_DEV_ACCOUNT": "stalwart-stored", "MAILCAL_KEYCHAIN_FAILS": calls,
        ]
        environment["MAILCAL_KEYCHAIN_ANSWERS_ONCE"] = answers?.path
        let size = ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategory\(textSize)"]
        return try ShowcaseApp.launch(environment, args: size)
    }

    private func assertRetryRecovers(refusing calls: String) throws {
        let answers = answersFile()
        defer { try? FileManager.default.removeItem(at: answers) }
        let app = try launch(refusing: calls, until: answers)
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
        try assertMailboxOpens(app)
    }

    private func assertMailboxOpens(_ app: App) throws {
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
