// Contacts against the harness (docs/contacts.md §3, docs/contacts-pane.md rule 11): alice over
// JMAP (`stalwart`), whose one address book the app can write. A card is created at @test.local
// and deleted through the detail, asked first and named by its account, and read back over JMAP
// both ways; a person with two cards is asked which, and the detail is read again after one goes;
// and choosing alice's book from the list's title titles the list with its name. The showcase
// names every book "Contacts", as the list is called, so the title is proved here.
//
// The cards a case files are removed over JMAP however it ends, so a run leaves the harness as it
// found it. Needs `scripts/dev/harness.sh up`, and skips, saying why, without it.

import XCTest

@MainActor
final class ContactsHarnessTests: XCTestCase {
    private let book = "Stalwart Address Book (alice@test.local)"

    func testACreatedContactIsDeletedAfterAskingAndLeavesTheList() async throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        // At @test.local, which resolves nowhere: nothing a run writes may name a real address.
        let email = "ui-delete-\(Int(Date().timeIntervalSince1970) % 100_000)@test.local"
        addTeardownBlock { _ = try? await HarnessContacts.count(email, remove: true) }

        try ShowcaseApp.tab("Contacts", in: app)
        try app.press(.button("New contact"), timeout: 60, "no New contact: alice has no writable book")
        try app.fill(.text("First name").role("AXTextField"), "Delete")
        try app.fill(.text("Last name").role("AXTextField"), "Probe")
        try app.fill(.text("Email").role("AXTextField"), email)
        try app.press(.button("Save"))
        try app.waitGone(.button("Save"), timeout: 10, "the editor stayed open after Save")
        let created = try await HarnessContacts.count(email)
        XCTAssertEqual(created, 1, "the create did not reach alice's address book")

        // Narrowed to the one card, so the list cannot hide its row below the fold.
        try app.fill(.id("ContactsSearch"), email)
        let row = Filter.textLike(email).role("AXButton")
        try app.press(row, timeout: 60, "the created contact was never listed")

        try app.press(.id("ContactDelete"), "an editable contact's detail offers no Delete")
        // One card, so no "which account?": straight to the confirmation, naming the account.
        try app.wait(.textLike("Delete this contact from alice@test.local?"),
                     "the delete did not ask first, naming the account")
        XCTAssertFalse(try app.exists(.textLike("Which account")),
                       "a person with one card was asked which account to delete it from")
        try app.press(.button("Delete"), "the confirmation has no Delete")

        // The detail closes (an iPhone pops back to the list), and the list no longer holds it.
        // In that order: while the iPhone's detail covers the list, no row of it is on screen.
        try app.waitGone(.id("ContactDelete"), timeout: 30,
                         "the detail of a contact whose only card was deleted stayed open")
        try app.wait(.id("ContactsSearch"), "the list did not come back")
        try app.waitGone(row, timeout: 30, "the deleted contact is still listed")
        // The row leaves as the core takes the delete; the server has it once the write settles.
        try await settles(email, at: 0, "the card is still in alice's address book")
    }

    /// One person, two cards in alice's one book: a delete asks which card first, and once one is
    /// gone the open detail is read again, so the next Delete goes straight to the confirmation.
    /// The list row is the same before and after the first delete, so nothing but the settled
    /// write tells the detail to read again; one still offering the deleted card would ask which.
    func testDeletingOneOfTwoCardsLeavesTheOtherAndAsksNoMore() async throws {
        let email = "ui-twin-\(Int(Date().timeIntervalSince1970) % 100_000)@test.local"
        addTeardownBlock { _ = try? await HarnessContacts.count(email, remove: true) }
        try await HarnessContacts.create("Twin Probe", email)
        try await HarnessContacts.create("Twin Probe", email)

        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try ShowcaseApp.tab("Contacts", in: app)
        try app.fill(.id("ContactsSearch"), email)
        try app.press(Filter.textLike(email).role("AXButton"), timeout: 60,
                      "the two seeded cards were never listed")

        try app.press(.id("ContactDelete"), "an editable contact's detail offers no Delete")
        try app.wait(.textLike("Which account do you want to delete this contact from?"),
                     "a person with two cards was not asked which to delete")
        let cards = try app.waitAll(.button("alice@test.local"))
        XCTAssertEqual(cards.count, 2, "the question does not offer each card")
        try app.activate(cards[0])
        try app.wait(.textLike("Delete this contact from alice@test.local?"),
                     "the chosen card was not confirmed, naming the account")
        try app.press(.button("Delete"), "the confirmation has no Delete")
        try await settles(email, at: 1, "the chosen card was not deleted alone")

        try app.press(.id("ContactDelete"), "the detail offers no Delete for the card left")
        try app.wait(.textLike("Delete this contact from alice@test.local?"),
                     "the last card was not confirmed, naming the account")
        XCTAssertFalse(try app.exists(.textLike("Which account")),
                       "the detail still offered the deleted card: it was not read again")
        try app.press(.button("Delete"), "the confirmation has no Delete")
        try await settles(email, at: 0, "the last card was not deleted")
        try app.waitGone(.id("ContactDelete"), timeout: 30,
                         "the detail of a person with no card left stayed open")
    }

    /// Fails, saying `because`, unless alice's cards at `email` come to number `count` within half
    /// a minute.
    private func settles(_ email: String, at count: Int, _ because: String) async throws {
        var now = -1
        for _ in 0..<30 {
            now = try await HarnessContacts.count(email)
            if now == count { return }
            try await Task.sleep(for: .seconds(1))
        }
        XCTFail("\(because): alice has \(now) card(s) at \(email), not \(count)")
    }

    func testChoosingABookFromTheTitleTitlesTheList() throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try ShowcaseApp.tab("Contacts", in: app)
        let menu = try app.wait(.id("ContactsBooksMenu"), timeout: 60, "the title offers no books")

        try app.choose(.textLike(book), from: menu, "the menu does not list alice's book")
        try app.wait(.text(book), "choosing the book did not title the list with it")

        try app.choose(.text("All contacts"), from: try app.wait(.id("ContactsBooksMenu")))
        XCTAssertTrue(try app.goes(.text(book)), "All contacts left the list titled with the book")
    }
}
