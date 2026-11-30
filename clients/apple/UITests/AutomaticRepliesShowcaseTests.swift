// Settings → Automatic replies on the showcase (docs/automatic-replies.md rules 1 to 3,
// docs/settings.md row 10): the category after Rules and before Notifications, and the account
// picker naming every account used for mail. What the form does is `AutomaticRepliesHarnessTests`'.

import XCTest

@MainActor
final class AutomaticRepliesShowcaseTests: XCTestCase {
    func testAutomaticRepliesSitsAfterRulesAndBeforeNotifications() throws {
        let app = try ShowcaseApp.launch(["MAILCAL_SHOWCASE_SCREEN": "settings"])
        try app.wait(.text("Settings").role("AXHeading"), "Settings did not open")
        // Revealed first, then all three read at once: a swipe between two reads moves the rows.
        try SettingsCategories.reveal(rowFilter("Notifications"), in: app)
        let replies = try app.wait(rowFilter("Automatic replies"))
        let rules = try app.wait(rowFilter("Rules"))
        let notifications = try app.wait(rowFilter("Notifications"))
        let top = { (element: Element) in element.frame?.minY ?? 0 }
        XCTAssertLessThan(top(rules), top(replies), "Automatic replies is above Rules")
        XCTAssertLessThan(top(replies), top(notifications), "Automatic replies is below Notifications")
    }

    func testThePageNamesTheAccount() throws {
        let app = try SettingsCategories.open("Automatic replies")
        try app.wait(.id("automatic-replies-account"), "the page has no account picker")
        try app.wait(.text("Account"), "the account picker has no title")
    }

    /// A category's row: the iPhone hub's reads its summary after the name, the iPad sidebar's is
    /// the name alone.
    private func rowFilter(_ name: String) -> Filter {
        ShowcaseApp.pad ? .text(name) : .textLike("\(name), ").role("AXButton")
    }
}
