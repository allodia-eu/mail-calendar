// What a sideways swipe on a mail row uncovers. The list reads a row's swipe actions off the row
// itself, so ones put a level deeper are dropped without a word, and only a finger finds out.

import XCTest

@MainActor
final class RowSwipeTests: XCTestCase {
    /// What both directions run until Settings says otherwise. No other button on the mailbox or
    /// over an open message is called this.
    private let action = Filter.button("Move to Trash")

    func testAMessageUncoversItsActionOnTheSideSwiped() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        let message = ShowcaseApp.row(mentioning: "Your June usage report")
        let row = try XCTUnwrap(app.wait(message).frame)
        for (from, to, leading) in [(0.4, 0.65, true), (0.65, 0.4, false)] {
            try drag(app.wait(message), from: from, to: to, in: app)
            let button = try XCTUnwrap(app.wait(action, "the swipe uncovered nothing").frame)
            XCTAssertEqual(button.midX < row.midX, leading, "the action is on the other side")
            XCTAssertTrue(row.minY...row.maxY ~= button.midY, "the action is not on the message's row")
            try drag(app.wait(message), from: to, to: from, in: app)
            try app.waitGone(action, "the action stayed after the row was put back")
        }
    }

    /// A conversation has no swipe: it is acted on from its menu.
    func testAConversationUncoversNothing() throws {
        for (from, to) in [(0.4, 0.65), (0.65, 0.4)] {
            let app = try ShowcaseApp.launch()
            try ShowcaseApp.showMailbox(app)
            try drag(app.wait(ShowcaseApp.row(mentioning: "Q3 launch")), from: from, to: to, in: app)
            XCTAssertFalse(try app.appears(action, timeout: 2), "the conversation uncovered an action")
        }
    }

    /// A slow drag that ends short of the full swipe, which would run the action.
    private func drag(_ row: Element, from: Double, to: Double, in app: App) throws {
        let start = try app.point(row, at: CGVector(dx: from, dy: 0.5))
        let end = try app.point(row, at: CGVector(dx: to, dy: 0.5))
        start.press(forDuration: 0.05, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.2)
    }
}
