// Settings → Rules on the showcase (docs/mail-rules.md rules 1 to 4, docs/settings.md row 9): the
// category after Writing style's place and before Notifications, the account picker naming every
// account used for mail, and what the page says for an account whose server keeps no rules, which
// is every showcase account. What a rule's row and the editor do is `MailRulesHarnessTests`'.

import XCTest

@MainActor
final class MailRulesShowcaseTests: XCTestCase {
    func testRulesSitsBeforeNotifications() throws {
        let app = try ShowcaseApp.launch(["MAILCAL_SHOWCASE_SCREEN": "settings"])
        try app.wait(.text("Settings").role("AXHeading"), "Settings did not open")
        // Revealed first, then all three read at once: a swipe between two reads moves the rows.
        try SettingsCategories.reveal(rowFilter("Notifications"), in: app)
        let rules = try app.wait(rowFilter("Rules"))
        let notifications = try app.wait(rowFilter("Notifications"))
        let signatures = try app.wait(rowFilter("Signatures"))
        let top = { (element: Element) in element.frame?.minY ?? 0 }
        XCTAssertLessThan(top(signatures), top(rules), "Rules is above Signatures")
        XCTAssertLessThan(top(rules), top(notifications), "Rules is below Notifications")
    }

    func testThePageNamesTheAccountAndSaysItKeepsNoRules() throws {
        let app = try SettingsCategories.open("Rules")
        try app.wait(.text("Account"), "the page has no account picker")
        try app.wait(
            .text("This account’s server keeps no rules that can be changed here."),
            timeout: 30, "the page does not say the account keeps no rules")
        XCTAssertFalse(try app.exists(.button("New rule")), "New rule is offered with nothing to add to")
    }

    /// A category's row: the iPhone hub's reads its summary after the name, the iPad sidebar's is
    /// the name alone.
    private func rowFilter(_ name: String) -> Filter {
        ShowcaseApp.pad ? .text(name) : .textLike("\(name), ").role("AXButton")
    }
}
