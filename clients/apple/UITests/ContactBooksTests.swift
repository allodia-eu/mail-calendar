// The address books from the contacts list's title, where there is no pane beside it
// (docs/contacts-pane.md, rule 11), against the showcase: two accounts, one book each, and Pieter
// de Groot filed only in the second. Choosing the first account's book narrows the list in the
// core; a search that then finds nobody offers "Search all contacts", which widens and keeps the
// search. The book's name titling the list is proved against the harness (ContactsHarnessTests),
// since the showcase calls every book "Contacts".

import XCTest

@MainActor
final class ContactBooksTests: XCTestCase {
    private let elsewhere = Filter.textLike("Pieter de Groot").role("AXButton")
    private let here = Filter.textLike("Ahmed El Amrani").role("AXButton")

    func testChoosingABookNarrowsTheListAndSearchAllWidensIt() throws {
        let app = try ShowcaseApp.launch()
        try ShowcaseApp.tab("Contacts", in: app)
        try app.wait(elsewhere, "the showcase lists no Pieter de Groot")

        try chooseBook(under: "eva.jansen@example.com", in: app)
        try app.waitGone(elsewhere, timeout: 10, "choosing a book did not narrow the list")
        // The rows that stay are redrawn too; one read mid-redraw is not on screen.
        try app.settle()
        XCTAssertTrue(try app.exists(here), "choosing a book hid a contact filed in it")

        // Ticked in the menu, and All contacts no longer.
        try app.activate(try app.wait(.id("ContactsBooksMenu")))
        XCTAssertTrue(try book(under: "eva.jansen@example.com", in: app).selected,
                      "the chosen book is not ticked")
        XCTAssertFalse(try app.wait(.text("All contacts").role("AXButton")).selected,
                       "All contacts is still ticked with a book chosen")
        try app.escape(from: try app.wait(.text("All contacts").role("AXButton")))
        try app.waitGone(.text("All contacts").role("AXButton"), "the menu did not close")

        try app.fill(.id("ContactsSearch"), "Pieter")
        try app.press(.button("Search all contacts"),
                      "a search that found nobody in the book offers no way out")
        try app.wait(elsewhere, "Search all contacts did not widen the list")
        XCTAssertEqual(try app.wait(.id("ContactsSearch")).value, "Pieter",
                       "Search all contacts dropped the search")
    }

    /// The menu's row for the book listed first under `address`: the books are rows of the menu,
    /// and the addresses headings above them, so a book is found by where it is drawn.
    private func book(under address: String, in app: App) throws -> Element {
        let heading = try app.wait(.text(address), "the menu has no heading \(address)")
        let top = heading.frame?.minY ?? 0
        let rows = try app.query(Filter().type("_UIContextMenuCellContentView"))
            .filter { ($0.frame?.minY ?? 0) > top }
            .sorted { ($0.frame?.minY ?? 0) < ($1.frame?.minY ?? 0) }
        return try XCTUnwrap(rows.first, "the menu lists no book under \(address)")
    }

    private func chooseBook(under address: String, in app: App) throws {
        try app.activate(try app.wait(.id("ContactsBooksMenu"), "the title offers no books"))
        try app.activate(try book(under: address, in: app))
    }
}
