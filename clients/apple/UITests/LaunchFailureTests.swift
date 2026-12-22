// A launch whose Keychain cannot be read (docs/boot-sequence.md): it says so and offers Retry, and
// never shows the add-an-account screen, which would read as every account having gone.
//
// `MAILCAL_KEYCHAIN_FAILS` answers every read as a locked device does. The showcase reads no
// Keychain, so this launches on the `first-run` namespace, which holds no account of anyone's.

import XCTest

@MainActor
final class LaunchFailureTests: XCTestCase {
    func testAKeychainThatCannotBeReadIsNotAFirstRun() throws {
        let app = try ShowcaseApp.launch(
            ["MAILCAL_DEV_ACCOUNT": "first-run", "MAILCAL_KEYCHAIN_FAILS": "1"], args: [])
        let message = Filter.textLike("Your stored accounts couldn’t be read")
        try app.wait(message, "the launch does not say that the accounts could not be read")
        XCTAssertFalse(try app.exists(.button("Get started")), "the welcome screen came up")
        XCTAssertFalse(try app.exists(.role("AXTextField")), "the add-an-account screen came up")

        try app.press(.button("Retry"))
        try app.settle()
        try app.wait(message, "Retry left the failure although the Keychain still does not answer")
    }
}
