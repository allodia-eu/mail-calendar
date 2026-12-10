// The composer's suggestion list answers the keyboard (docs/contacts.md §4): the top row starts
// highlighted, Up and Down move it with the caret left in To, Return adds it as a click does, and
// Escape closes the list. The keys are real ones, since which view hears them is the question: a
// SwiftUI host can take an arrow key before the field does, on a hardware keyboard most of all.

import XCTest

@MainActor
final class RecipientKeyboardTests: XCTestCase {
    private let to = Filter.text("To").role("AXTextField")
    /// Matches Sofie Vermeulen and Sofia Ruiz in the showcase's address books.
    private let prefix = "sof"

    func testTheTopRowStartsHighlightedAndUpDownAndReturnPickIt() throws {
        let app = try openComposer()
        RecipientKeys.type(prefix, in: app)
        let rows = try RecipientKeys.rows(app, atLeast: 2, "the list did not offer two people")
        try RecipientKeys.expectHighlighted(0, in: app, "before any key")

        RecipientKeys.press(.downArrow, in: app)
        try RecipientKeys.expectHighlighted(1, in: app, "after Down")
        RecipientKeys.press(.upArrow, in: app)
        try RecipientKeys.expectHighlighted(0, in: app, "after Up")

        RecipientKeys.press(.return, in: app)
        try app.wait(
            pill(RecipientKeys.address(rows[0])), timeout: 5,
            "Return did not add the highlighted row: \(RecipientKeys.state(to, in: app))")
        XCTAssertEqual(try app.wait(to).value, "", "the typed text stayed in the field")
        XCTAssertFalse(try app.exists(pill(prefix)), "Return added the typed text")
    }

    func testUpFromTheTopRowLeavesTheTypedText() throws {
        let app = try openComposer()
        RecipientKeys.type(prefix, in: app)
        try RecipientKeys.rows(app, atLeast: 1, "the list did not open")
        RecipientKeys.press(.upArrow, in: app)
        try RecipientKeys.expectHighlighted(nil, in: app, "after Up from the top row")
        RecipientKeys.press(.downArrow, in: app)
        try RecipientKeys.expectHighlighted(0, in: app, "after Down from no highlight")
    }

    /// ⚠️ Skipped: on an iPhone or iPad simulator, XCUITest's Escape (`typeKey(.escape)`, or a
    /// typed `\u{1b}`) never reaches the app. No press arrives at the first responder, though Up
    /// and Down arrive the same way. It needs a physical iPad with a keyboard.
    func testEscapeClosesTheListAndKeepsTheText() throws {
        try XCTSkipIf(true, "XCUITest's Escape does not reach the app on a simulator")
        let app = try openComposer()
        RecipientKeys.type(prefix, in: app)
        try RecipientKeys.rows(app, atLeast: 1, "the list did not open")
        RecipientKeys.press(.escape, in: app)
        XCTAssertTrue(try app.goes(RecipientKeys.row), "Escape left the list open: \(RecipientKeys.state(to, in: app))")
        XCTAssertEqual(try app.wait(to).value, prefix, "Escape changed the typed text")
        XCTAssertTrue(try app.exists(.button("Send")), "Escape closed the composer")
    }

    /// A whole new address that begins a known one is never swapped for the known one.
    func testAWholeNewAddressStartsWithNothingHighlighted() throws {
        let app = try openComposer()
        let typed = "tom.devries@northwind.ex"
        RecipientKeys.type(typed, in: app)
        try RecipientKeys.rows(app, atLeast: 1, "the known address was not offered")
        try RecipientKeys.expectHighlighted(nil, in: app, "for a whole address")
        RecipientKeys.press(.return, in: app)
        try app.wait(
            pill(typed), timeout: 5, "Return did not add the address as typed: \(RecipientKeys.state(to, in: app))")
        XCTAssertFalse(
            try app.exists(pill("tom.devries@northwind.example")), "the known address replaced the typed one")
    }

    private func openComposer() throws -> App {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        try app.press(.button("New Mail"))
        try app.wait(Filter().type("WKWebView"), "the composer drew no editor")
        return app
    }

    /// A finished address's remove control, which names it.
    private func pill(_ address: String) -> Filter {
        .button("\(address), Remove recipient")
    }
}
