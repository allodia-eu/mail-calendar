// Settings → Automatic replies against the harness (docs/automatic-replies.md rules 5 to 8, 10, 11
// and 13): alice over JMAP (`stalwart`), whose reply is the server's `VacationResponse`. A start is
// given a day and a time and taken away again, the message is written in the composer's sheet and
// shown on the form, and the reply is switched on, saved, read back and switched off again. The
// showcase offers no reply, so this needs the harness (`scripts/dev/harness.sh up`) and skips,
// saying why, without it.

import XCTest

@MainActor
final class AutomaticRepliesHarnessTests: XCTestCase {
    private let toggle = Filter.id("automatic-replies-switch").role("AXSwitch")
    private let save = Filter.id("automatic-replies-save").role("AXButton")

    func testTheReplyIsWrittenSwitchedOnSavedAndSwitchedOff() throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try HarnessApp.openSettings("Automatic replies", landed: .id("automatic-replies-account"), in: app)
        try app.wait(toggle.enabled(true), timeout: 30, "the reply was never read")
        try switchOffWhatAnEarlierRunLeft(app)

        // Nothing changed yet: Save is held, drawn held at once, and Discard is not offered.
        XCTAssertFalse(try reveal(save, in: app).enabled, "Save is offered with nothing changed")
        XCTAssertFalse(try app.exists(.id("automatic-replies-discard")), "Discard is offered")

        // A start: switched on it has a day and a time; switched off it says what none means.
        let start = Filter.id("automatic-replies-start").role("AXSwitch")
        try app.toggle(try reveal(start, in: app, back: true), to: true)
        try app.wait(.id("automatic-replies-start-time"), "a start with a day has no time")
        try reveal(.id("automatic-replies-discard").role("AXButton"), in: app)
        try app.toggle(try reveal(start, in: app, back: true), to: false)
        try app.wait(.text("As soon as it is on"), "no start does not say what it means")
        try app.waitGone(.id("automatic-replies-start-time"), timeout: 5, "a time is shown with no day")

        // The message, written in the composer's sheet and shown on the form once it is closed.
        let stamp = String(Int(Date().timeIntervalSince1970) % 100_000)
        let words = "Away until Monday \(stamp)"
        try write(words, in: app)
        XCTAssertTrue(
            try HarnessApp.wait(until: {
                try app.wait(.id("automatic-replies-message")).value?.contains(words) == true
            }, for: 10),
            "the form does not show what was written")

        // Switched on and saved: written, read back, and nothing left to save.
        try app.toggle(try reveal(toggle, in: app, back: true), to: true)
        try reveal(save, in: app)
        try app.press(save.enabled(true), "Save is held for a reply with a message")
        try app.wait(.text("Saved."), timeout: 30, "the save was not confirmed")
        XCTAssertTrue(
            try HarnessApp.wait(until: { try !app.wait(save).enabled }), "Save is still offered after saving")
        XCTAssertEqual(
            try reveal(toggle, in: app, back: true).active, true, "the reply came back off")

        try switchOff(app)
    }

    // MARK: Steps

    /// Opens the editor from the form's Message row, types `words` over what it holds and closes it.
    private func write(_ words: String, in app: App) throws {
        try reveal(.id("automatic-replies-message"), in: app)
        try app.press(.id("automatic-replies-message").enabled(true), "the message row is held")
        try app.wait(.id("automatic-replies-editor-done").role("AXButton"), "the editor did not open")
        let web = app.input.webViews.firstMatch
        XCTAssertTrue(
            web.textViews.firstMatch.waitForExistence(timeout: ShowcaseApp.timeout),
            "the editor drew no message")
        web.textViews.firstMatch.tap()
        try app.waitForFocus(in: web)
        try ShowcaseApp.attachHardwareKeyboard(app)
        try app.key("a", .command)
        try app.typeKeys(words)
        XCTAssertTrue(
            web.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch
                .waitForExistence(timeout: 5),
            "nothing was typed")
        try app.press(.id("automatic-replies-editor-done").role("AXButton"))
        try app.waitGone(.id("automatic-replies-editor-done"), timeout: 10, "Done left the editor open")
    }

    /// Switches the reply off and saves, so the next run and the notice start from off.
    private func switchOff(_ app: App) throws {
        try reveal(toggle, in: app, back: true)
        try app.toggle(try app.wait(toggle.enabled(true)), to: false)
        try reveal(save, in: app)
        try app.press(save.enabled(true), "Save is held for switching the reply off")
        XCTAssertTrue(
            try HarnessApp.wait(until: { try !app.wait(save).enabled }), "Save is still offered after saving")
        XCTAssertEqual(
            try reveal(toggle, in: app, back: true).active, false, "the reply did not stay off")
    }

    @discardableResult
    private func reveal(_ filter: Filter, in app: App, back: Bool = false) throws -> Element {
        try SettingsCategories.reveal(filter, in: app, back: back)
    }

    private func switchOffWhatAnEarlierRunLeft(_ app: App) throws {
        if try app.wait(toggle).active == true { try switchOff(app) }
    }
}
