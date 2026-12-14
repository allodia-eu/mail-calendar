// The controls around the mail search field (`docs/search.md`, rules 4, 6, 11, 12 and 13), on
// iPhone and iPad.
//
// What the scopes are, which searches are recent and what the form's fields mean as a query are
// the core's, and its own tests hold them. What is the app's: the scope menu is up before anything
// is typed and names the scope in force, clearing the field puts it back, a submitted search is
// offered under the empty field and can be removed there, and the form opens on the field and
// writes its fields back into it.

import XCTest

@MainActor
final class SearchControlsTests: XCTestCase {
    private let field = Filter.text("Search mail").role("AXSearchField")
    private let scope = Filter.id("search.scope")
    private let recent = Filter.id("search.recent")

    func testTheScopeMenuNamesTheScopeAndClearingResetsIt() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        try app.tap(try app.wait(field, "the mailbox bar has no search field"))

        if ShowcaseApp.pad {
            // On an iPad the menu waits for the first letter (docs/search.md, "Where the field
            // lives"): opening it would end the search of an empty field and lose the pick.
            XCTAssertTrue(try app.goes(scope, timeout: 2), "the iPad offered the scope menu on an empty field")
        } else {
            try app.wait(scope, "search showed no scope menu before anything was typed")
        }

        try app.fill(field, "lunch")
        let menu = try app.wait(scope, "search showed no scope menu once something was typed")
        let initial = try XCTUnwrap(menu.value, "the scope menu names no scope")
        XCTAssertNotEqual(initial, "Current folder", "the default scope is the narrowest one")
        try app.choose(.button("Current folder"), from: menu, "the scope menu has no Current folder")
        try waitValue(scope, "Current folder", in: app, "picking a scope did not relabel the menu")

        try app.fill(field, "")
        if ShowcaseApp.pad {
            // The menu went with the text; it comes back naming the scope in force.
            try app.fill(field, "lunch")
        }
        try waitValue(scope, initial, in: app, "clearing the field left the narrowed scope in force")
    }

    func testASubmittedSearchIsOfferedAgainAndCanBeRemoved() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        try app.tap(try app.wait(field, "the mailbox bar has no search field"))
        // Typed with the keyboard: Return is what submits, and submitting is what records.
        app.input.typeText("quarterly\n")
        try app.settle()

        try app.fill(field, "")
        let row = try app.wait(
            .button("quarterly"), timeout: 10,
            "the submitted search is not offered under the empty field")
        XCTAssertEqual(row.id, "search.recent", "the row offered is not a recent search: \(row)")
        XCTAssertGreaterThanOrEqual(row.frame?.height ?? 0, 44, "the row is shorter than a fingertip")

        try app.press(.id("search.recent.forget"))
        try app.waitGone(recent, "removing the recent search left it listed")
    }

    func testTheFormOpensOnTheFieldAndWritesAQuery() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        try app.tap(try app.wait(field, "the mailbox bar has no search field"))
        try app.fill(field, "planning from:bob")
        try app.settle()

        try app.press(.id("search.options"), "search showed no button for the search form")
        let from = try app.wait(.id("search.form.from"), "the search form did not open")
        XCTAssertEqual(from.value, "bob", "the form did not read From out of the field")
        XCTAssertEqual(
            try app.wait(.id("search.form.keywords")).value, "planning",
            "the form did not keep the rest of the field in Keywords")

        try app.fill(.id("search.form.subject"), "budget")
        try app.press(.id("search.form.search"))
        try app.waitGone(.id("search.form.search"), "Search left the form open")

        let query = try app.read(try app.wait(field)).value ?? ""
        XCTAssertTrue(query.contains("from:bob"), "the field lost From: \(query)")
        XCTAssertTrue(query.contains("budget"), "the field did not gain the subject: \(query)")
    }

    /// A touch form draws a field's prompt but not its title, and the form opens filled in, which
    /// hides a prompt too: each field has to carry its name where it can be seen. The name is part
    /// of the field for VoiceOver, so what shows it is the room before the field: a field without
    /// it starts where the footer's text does.
    func testTheFormNamesEachField() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        try app.tap(try app.wait(field, "the mailbox bar has no search field"))

        try app.press(.id("search.options"), "search showed no button for the search form")
        let hint = try app.wait(
            .text("Names or addresses, separated by commas"),
            "the form no longer says From and To take several people")
        let inset = try XCTUnwrap(hint.frame).minX
        for (name, id) in [("From", "from"), ("To", "to"), ("Subject", "subject"), ("Keywords", "keywords")] {
            let input = try app.wait(.id("search.form.\(id)"), "the search form has no \(name) field")
            XCTAssertEqual(input.label, name, "the \(name) field is not named \(name) for VoiceOver")
            XCTAssertGreaterThan(
                try XCTUnwrap(input.frame).minX, inset + 20, "the \(name) field leaves no room for its name")
        }
    }

    /// The form's Search in chooses the scope before anything is typed: on an iPad it is the
    /// only way to, since the menu beside the field waits for the first letter there.
    func testTheFormChoosesAScopeBeforeAnythingIsTyped() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.showMailbox(app)
        try app.tap(try app.wait(field, "the mailbox bar has no search field"))

        try app.press(.id("search.options"), "search showed no button for the search form")
        try app.wait(.id("search.form.from"), "the search form did not open")
        try app.press(.button("Current folder"), "the form's Search in has no Current folder")
        try app.press(.button("Cancel"))
        try app.waitGone(.id("search.form.from"), "Cancel left the form open")

        try app.fill(field, "lunch")
        try waitValue(scope, "Current folder", in: app, "the scope chosen in the form is not in force")
    }

    /// Waits until the element `filter` finds says `value`: a pick lands in the next snapshot.
    private func waitValue(
        _ filter: Filter, _ value: String, in app: App, _ because: String
    ) throws {
        let deadline = Date().addingTimeInterval(10)
        var seen: String?
        while Date() < deadline {
            seen = try app.query(filter).first?.value
            if seen == value { return }
            try app.settle(quietMs: 200, capMs: 2000)
        }
        XCTFail("\(because): it says \(seen ?? "nothing"), not \(value)\n\(app.dump())")
    }
}
