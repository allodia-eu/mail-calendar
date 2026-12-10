// The event editor's invitee field and the scheduling assistant's add field share the composer's
// recipient control, and so its keys (docs/contacts.md §4): the top row starts highlighted and
// Return invites it; a whole new address that begins a known one is invited as typed.
//
// The design sync is reached through the Agenda, as `SchedulingAssistantTests` reaches it.

import XCTest

@MainActor
final class InviteeKeyboardTests: XCTestCase {
    /// Lena Novak, in the showcase's address book and not on the design sync.
    private let prefix = "lena"
    private let known = "lena.novak@example.eu"
    /// A whole address that `tom.devries@northwind.example` begins with.
    private let newAddress = "tom.devries@northwind.ex"

    func testReturnInvitesTheHighlightedRowInTheEditor() throws {
        let app = try openDesignSyncEditor()
        try focus(.textLike("Invite by email address").role("AXTextField"), in: app)
        try pick(in: app)
        try app.wait(invited(known), timeout: 5, "Return did not invite the highlighted row: \(RecipientKeys.state(editorField, in: app))")
    }

    func testAWholeNewAddressIsInvitedAsTypedInTheEditor() throws {
        let app = try openDesignSyncEditor()
        try focus(.textLike("Invite by email address").role("AXTextField"), in: app)
        try typeNew(in: app)
        try app.wait(invited(newAddress), timeout: 5, "Return did not invite the address as typed: \(RecipientKeys.state(editorField, in: app))")
    }

    /// The full assistant is the iPad's (docs/scheduling-assistant.md, rule 14).
    func testReturnInvitesTheHighlightedRowInTheAssistant() throws {
        try XCTSkipUnless(ShowcaseApp.pad, "the phone draws a strip with no add field")
        let app = try openAssistant()
        try focus(addField, in: app)
        try pick(in: app)
        try app.wait(.id("scheduling-row-\(known)"), timeout: 5, "Return did not add the highlighted row")
    }

    func testAWholeNewAddressIsAddedAsTypedInTheAssistant() throws {
        try XCTSkipUnless(ShowcaseApp.pad, "the phone draws a strip with no add field")
        let app = try openAssistant()
        try focus(addField, in: app)
        try typeNew(in: app)
        try app.wait(.id("scheduling-row-\(newAddress)"), timeout: 5, "Return did not add the address as typed")
    }

    private var editorField: Filter { .textLike("Invite by email address").role("AXTextField") }
    private var addField: Filter { .id("scheduling-add-required").role("AXTextField") }

    private func pick(in app: App) throws {
        RecipientKeys.type(prefix, in: app)
        let rows = try RecipientKeys.rows(app, atLeast: 1, "the list did not offer \(known)")
        XCTAssertEqual(rows.first.map(RecipientKeys.address), known, "the top row is someone else")
        try RecipientKeys.expectHighlighted(0, in: app, "before any key")
        RecipientKeys.press(.return, in: app)
    }

    private func typeNew(in app: App) throws {
        RecipientKeys.type(newAddress, in: app)
        try RecipientKeys.rows(app, atLeast: 1, "the known address was not offered")
        try RecipientKeys.expectHighlighted(nil, in: app, "for a whole address")
        RecipientKeys.press(.return, in: app)
    }

    /// Puts the caret in the field with a real tap, as a person would.
    private func focus(_ field: Filter, in app: App) throws {
        try app.tap(try reveal(field, in: app))
        try app.settle()
    }

    private func invited(_ address: String) -> Filter {
        .textLike("Remove \(address)").role("AXButton")
    }

    private func openAssistant() throws -> App {
        let app = try openDesignSyncEditor()
        try app.activate(try reveal(.id("scheduling-open"), in: app))
        try app.wait(addField, "the assistant drew no add field")
        return app
    }

    private func openDesignSyncEditor() throws -> App {
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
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
        return app
    }

    /// The element `filter` matches, scrolling the editor until it is drawn.
    @discardableResult
    private func reveal(_ filter: Filter, in app: App) throws -> Element {
        for _ in 0..<8 {
            if let element = try app.query(filter).first { return element }
            app.input.swipeUp()
            try app.settle()
        }
        return try app.wait(filter, timeout: 1, "could not scroll to \(filter)")
    }
}
