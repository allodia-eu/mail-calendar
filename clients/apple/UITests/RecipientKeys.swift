// Reading and steering a recipient field's suggestion list from the keyboard (docs/contacts.md §4),
// shared by the composer's, the event editor's and the scheduling assistant's fields.

import XCTest

@MainActor
enum RecipientKeys {
    /// The rows of the open list, top to bottom.
    static let row = Filter.id("recipient-suggestion")

    /// One key at a time, as a person types: each keystroke asks the core again.
    static func type(_ text: String, in app: App) {
        for letter in text {
            app.input.typeText(String(letter))
        }
    }

    /// ⚠️ Return goes as a typed newline, as `RecipientFinishTests` sends it: on a simulator
    /// `typeKey(.return)` with the list open reached nothing, the field and its list unchanged.
    static func press(_ key: XCUIKeyboardKey, in app: App) {
        if key == .return {
            app.input.typeText("\n")
        } else {
            app.input.typeKey(key, modifierFlags: [])
        }
    }

    /// The open list once it holds at least `count` rows.
    @discardableResult
    static func rows(_ app: App, atLeast count: Int, _ because: String) throws -> [Element] {
        let deadline = Date().addingTimeInterval(10)
        var rows: [Element] = []
        while Date() < deadline {
            rows = try ordered(app)
            if rows.count >= count { return rows }
            try app.settle(quietMs: 150, capMs: 1000)
        }
        XCTFail("\(because): \(rows.count) rows, wanted \(count)")
        return rows
    }

    /// Which row is highlighted, once that is `expected`; fails saying what was highlighted.
    static func expectHighlighted(_ expected: Int?, in app: App, _ because: String) throws {
        let deadline = Date().addingTimeInterval(5)
        var seen: Int?
        while Date() < deadline {
            seen = try ordered(app).firstIndex { $0.selected }
            if seen == expected { return }
            try app.settle(quietMs: 100, capMs: 500)
        }
        XCTFail("\(because): highlighted \(String(describing: seen)), wanted \(String(describing: expected))")
    }

    /// The address a row offers: what follows its name, when it has one ("Name, address").
    static func address(_ row: Element) -> String {
        (row.text.last ?? "").components(separatedBy: ", ").last ?? ""
    }

    /// What the field and its list hold now, for a failure to say.
    static func state(_ field: Filter, in app: App) -> String {
        let value = (try? app.query(field).first?.value) ?? nil
        let rows = (try? ordered(app).map { "\($0.label)\($0.selected ? " [highlighted]" : "")" }) ?? []
        let pills = (try? app.query(.textLike("Remove").role("AXButton")).map(\.label)) ?? []
        return "field=\(value ?? "nil") rows=\(rows) removes=\(pills)"
    }

    private static func ordered(_ app: App) throws -> [Element] {
        try app.query(row).sorted { ($0.frame?.minY ?? 0) < ($1.frame?.minY ?? 0) }
    }
}
