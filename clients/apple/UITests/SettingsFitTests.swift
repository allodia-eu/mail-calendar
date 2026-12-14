// Every Settings page fits the screen's width (docs/client-traps.md, Apple: a page wider than the
// screen), in the two catalog languages with the longest copy.
//
// A page wider than the screen is centred and cut on both edges, and nothing on it says so: it
// takes a long value (an account's address beside "Rules not available") or a long language to
// push one row past the width, which the English suites never have.

import XCTest

@MainActor
final class SettingsFitTests: XCTestCase {
    /// Settings' title and its categories, as each language names them. Writing style, Privacy
    /// and the Allodia account are drawn only where the build or the core offers them, so they are
    /// checked where they are there.
    private static let pages: [String: (title: String, categories: [String], optional: Set<String>)] = [
        "nl": (
            "Instellingen",
            [
                "Algemeen", "Agenda", "Videovergaderen", "Lezen", "Opstellen", "Handtekeningen",
                "Schrijfstijl", "Regels", "Automatische antwoorden", "Meldingen", "Privacy",
                "Accounts", "Diagnostiek", "Geavanceerd", "Over",
            ],
            ["Schrijfstijl", "Privacy"]
        ),
        "de": (
            "Einstellungen",
            [
                "Allgemein", "Kalender", "Videokonferenzen", "Lesen", "Verfassen", "Signaturen",
                "Schreibstil", "Regeln", "Automatische Antworten", "Benachrichtigungen",
                "Datenschutz", "Konten", "Diagnose", "Erweitert", "Über",
            ],
            ["Schreibstil", "Datenschutz"]
        ),
    ]

    func testEveryPageFitsInDutch() throws { try everyPageFits("nl") }

    func testEveryPageFitsInGerman() throws { try everyPageFits("de") }

    private func everyPageFits(_ language: String) throws {
        let page = try XCTUnwrap(Self.pages[language])
        let app = try ShowcaseApp.launch(["MAILCAL_SHOWCASE_SCREEN": "settings"], language: language)
        try app.wait(.text(page.title).role("AXHeading"), "Settings did not open")
        let width = app.input.frame.width

        for category in page.categories {
            guard try reach(category, in: app) else {
                XCTAssertTrue(page.optional.contains(category), "Settings has no \(category) row")
                continue
            }
            // A page asks the core for what it shows (Rules' accounts, for one) after it appears.
            try app.settle(quietMs: 500)
            // What a person reads or presses: a container (a group, a list's section background,
            // which UIKit draws past the edges on purpose) is not itself cut off.
            let past = try app.query(Filter()).filter { element in
                guard element.role != "AXGroup", let frame = element.frame, frame.width > 0 else {
                    return false
                }
                return frame.minX < -1 || frame.maxX > width + 1
            }
            XCTAssertTrue(
                past.isEmpty,
                "\(category) (\(language)) is wider than the screen: \(past.prefix(4))")
            if !ShowcaseApp.pad {
                try ShowcaseApp.back(app)
                try app.wait(.text(page.title).role("AXHeading"), "Back did not return to Settings")
            }
        }
    }

    /// Opens `category` from the iPhone's hub or the iPad's sidebar; `false` when it has no row.
    private func reach(_ category: String, in app: App) throws -> Bool {
        var found = try SettingsCategories.row(category, in: app)
        for _ in 0..<4 where found == nil {
            app.input.swipeUp()
            found = try SettingsCategories.row(category, in: app)
        }
        guard let found else { return false }
        try app.tap(found)
        return true
    }
}
