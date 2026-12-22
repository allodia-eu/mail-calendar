// Reaching a Settings category from the showcase's Settings screen, on the iPhone's hub and in the
// iPad's sidebar alike, and bringing a control on a long category into view.

import UIKit
import XCTest

@MainActor
enum SettingsCategories {
    /// Launches on Settings with `hooks` and opens the category called `name`.
    static func open(_ name: String, hooks: [String: String] = [:]) throws -> App {
        let app = try ShowcaseApp.launch(hooks.merging(["MAILCAL_SHOWCASE_SCREEN": "settings"]) { $1 })
        try app.wait(.text("Settings").role("AXHeading"), "Settings did not open")
        try go(to: name, in: app)
        return app
    }

    /// Opens the category called `name` from Settings' hub or sidebar, already on screen.
    static func go(to name: String, in app: App) throws {
        var found = try row(name, in: app)
        for _ in 0..<4 where found == nil {
            app.input.swipeUp()
            found = try row(name, in: app)
        }
        try app.tap(try XCTUnwrap(found, "Settings has no \(name) row"))
    }

    /// The category's row: on the iPhone's hub a button whose label leads with the name, in the
    /// iPad's sidebar the name alone, as text. `nil` while it is not drawn.
    static func row(_ name: String, in app: App) throws -> Element? {
        if ShowcaseApp.pad {
            return try app.query(.text(name)).first
        }
        return try app.query(.textLike(name).role("AXButton")).first { $0.label.hasPrefix("\(name), ") }
    }

    /// Scrolls the category until `filter` is on screen, and returns it: a form draws only the rows
    /// on screen. `back` scrolls towards the top.
    @discardableResult
    static func reveal(_ filter: Filter, in app: App, back: Bool = false) throws -> Element {
        for _ in 0..<8 where try !app.exists(filter) {
            if back { app.input.swipeDown() } else { app.input.swipeUp() }
            try app.settle()
        }
        return try app.wait(filter, "\(filter) is not on the page")
    }
}
