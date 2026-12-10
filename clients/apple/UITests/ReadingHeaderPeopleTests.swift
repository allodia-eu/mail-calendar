// Each person in the reading header is a target of their own, and a finger on one opens its menu
// (`docs/reading-actions.md`, "People in the header").
//
// A unit test sees which entries the core lists; only this sees where a finger lands. The sender's
// lines sit right above the recipients line that opens the details, so a target that reaches over
// its neighbour takes the touch meant for it.

import XCTest

@MainActor
final class ReadingHeaderPeopleTests: XCTestCase {
    /// The sender's name and address lines each open the sender's menu, touched at their centre
    /// and held, and neither opens the details below them instead.
    func testEachSenderLineOpensItsMenu() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.openMessage(containing: "kickoff", in: app)

        // Until the details are open, the sender's lines are the header's only people.
        let people = Filter.textLike("Actions for").role("AXButton")
        let lines = try app.waitAll(people, "the reading header drew no person to act on").count
        for index in 0..<lines {
            for held in [false, true] {
                let line = try app.waitAll(people)[index]
                if held {
                    try app.longPress(line)
                } else {
                    try app.tap(line)
                }
                let gesture = held ? "holding" : "touching"
                XCTAssertTrue(
                    try app.appears(.button("Copy address"), timeout: 5),
                    "\(gesture) sender line \(index + 1) of \(lines) did not open its menu\n\(app.dump())"
                )
                XCTAssertTrue(try app.exists(.button("New message")), "the menu has no New message")
                try app.escape(from: app.wait(.button("Copy address")))
                try app.waitGone(.button("Copy address"), "the person menu did not close")
                // The details name every person again, each a target of their own. Counted once
                // the menu has gone: while it is up, the header behind it is out of reach.
                XCTAssertEqual(
                    try app.waitAll(people).count, lines,
                    "\(gesture) sender line \(index + 1) opened the details"
                )
            }
        }
    }
}
