// The scheduling assistant against the showcase (docs/scheduling-assistant.md): the Monday design
// sync, opened in the editor, with an invitee whose calendar is not shared with the account. An
// iPhone draws the strip under the invitees (rule 15); an iPad opens the full view (rule 14).
//
// Reached through the Agenda, which lists the whole week whatever day the test runs on.

import XCTest

@MainActor
final class SchedulingAssistantTests: XCTestCase {
    private let notShared = "daniel.owusu@northwind.example"

    /// Somebody whose busy times cannot be read is said in words, never drawn as free, so the
    /// summary does not say everyone is free; and a suggested time moves the meeting.
    func testUnknownIsSaidAndASuggestionMovesTheMeeting() throws {
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try openDesignSyncEditor(app)
        try invite(notShared, in: app)

        if ShowcaseApp.pad {
            try app.activate(try reveal(.id("scheduling-open"), in: app))
            let row = try app.wait(
                .id("scheduling-row-\(notShared)"), "the assistant drew no row for the invitee")
            XCTAssertTrue(
                row.text.joined(separator: " ").contains("Calendar not shared with you"),
                "the row did not say why the busy times are unknown")
        } else {
            try reveal(.id("scheduling-summary"), in: app)
            XCTAssertTrue(
                try app.appears(.textLike("Calendar not shared with you")),
                "the strip did not say why the busy times are unknown")
        }

        let summary = try app.wait(.id("scheduling-summary"), "there is no summary line")
        XCTAssertEqual(
            summary.label, "Not everyone could be checked",
            "an unknown invitee must not count as free")

        let before = try app.wait(.id("scheduling-chosen"), "the chosen time is not drawn").label
        try app.activate(try reveal(.id("scheduling-suggestion"), in: app))
        try app.settle()
        XCTAssertNotEqual(
            try reveal(.id("scheduling-chosen"), in: app, back: true).label, before,
            "the suggestion did not move the meeting")
    }

    /// Opens the design sync's editor from the Agenda.
    private func openDesignSyncEditor(_ app: App) throws {
        try app.wait(.button("New Event"), "the calendar did not come up")
        try app.settle()
        if try app.exists(.button("Agenda")) {
            try app.press(.button("Agenda"))
        } else {
            let picker = try app.query(.textLike("View, ").role("AXButton"))
                .first { $0.label.hasPrefix("View, ") }
            let menu = try picker ?? app.wait(.button("More actions"))
            try app.choose(.button("Agenda"), from: menu)
        }
        try app.tap(try app.wait(.textLike("Design sync"), "the agenda did not list the design sync"))
        try app.press(.button("Edit"), "the design sync cannot be edited")
        try reveal(.textLike("Invite by email address"), in: app)
    }

    /// The element `filter` matches, scrolling the editor until it is drawn: a form draws only the
    /// rows on screen. `back` scrolls towards the top.
    @discardableResult
    private func reveal(_ filter: Filter, in app: App, back: Bool = false) throws -> Element {
        for _ in 0..<8 {
            if let element = try app.query(filter).first { return element }
            if back { app.input.swipeDown() } else { app.input.swipeUp() }
            try app.settle()
        }
        return try app.wait(filter, timeout: 1, "could not scroll to \(filter)")
    }

    /// Invites `address` through the editor's own field, unless the meeting has them already.
    private func invite(_ address: String, in app: App) throws {
        try app.fill(.textLike("Invite by email address").role("AXTextField"), address)
        try app.press(.button("Invite"))
        try app.wait(.textLike("Remove \(address)").role("AXButton"), "the invitee was not added")
    }
}
