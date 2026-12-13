// The mail list's filter and sort menu, and the chip of a filter in force (`docs/list-view.md`),
// on iPhone and iPad.
//
// What the menu offers and what a pick does are the core's, and its own tests hold them. What is
// the app's: the menu is reachable from the list's bar, a pick sends what the item says, and the
// chip that follows is one press, big enough for a finger, away from all the mail again.

import UIKit
import XCTest

@MainActor
final class ListViewMenuTests: XCTestCase {
    private let menu = Filter.id("list-view.menu")
    private let chip = Filter.id("list-view.chip")

    func testUnreadFromTheMenuShowsAChipThatClearsIt() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        let button = try app.wait(menu, "the mailbox bar has no filter and sort menu")
        XCTAssertFalse(try app.exists(chip), "a chip stood before any filter was set")

        try app.choose(.button("Unread"), from: button, "the menu has no Unread")

        let shown = try app.wait(chip, timeout: 10, "choosing Unread showed no chip")
        XCTAssertTrue(shown.text.contains("Unread"), "the chip does not name its filter: \(shown)")
        let frame = try XCTUnwrap(shown.frame, "the chip has no frame")
        XCTAssertGreaterThanOrEqual(frame.height, 44, "the chip is shorter than a fingertip")

        try app.press(chip)
        try app.waitGone(chip, "pressing the chip left the filter on")
    }
}
