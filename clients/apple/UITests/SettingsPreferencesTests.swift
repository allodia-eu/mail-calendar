// A Settings control draws what the core holds, and nothing of its own: a change is sent as an
// intent and the control follows when the `Surface::Settings` signal brings the stored value back.
// So a control that stops redrawing is a broken read-back, and the control snaps back to the old
// value the moment it is let go. These tests change a preference on iPhone and read the control
// twice: at once, and after leaving the category and opening it again, which builds it anew from
// the model.
//
// The showcase persists nothing, so a change made here does not reach the next launch or the next
// test.

import UIKit
import XCTest

@MainActor
final class SettingsPreferencesTests: XCTestCase {
    func testTheDefaultZoomShowsANewStopAtOnceAndOnReturn() throws {
        try XCTSkipIf(ShowcaseApp.pad, "the iPad's Settings has a sidebar, not the phone's hub")
        let app = try ShowcaseApp.launch(["MAILCAL_SHOWCASE_SCREEN": "settings"]).input
        openCategory("Calendar", in: app)
        let zoom = app.buttons["settings-horizon"]
        XCTAssertTrue(zoom.waitForExistence(timeout: ShowcaseApp.timeout))
        let target = shows(zoom, "8 hours") ? "16 hours" : "8 hours"

        // A pop-up that does not redraw keeps showing the old stop after the menu closes.
        tap(zoom)
        tap(app.buttons[target])
        expect(zoom, toShow: target, "the default zoom did not follow the change")

        reopen("Calendar", in: app)
        expect(
            app.buttons["settings-horizon"], toShow: target,
            "the default zoom lost the change when the category was opened again"
        )
    }

    /// Settings draws a choice of one as a pop-up button, never as a wheel (the HIG's pop-up
    /// button; an inline picker outside a list is a wheel on iOS).
    func testTheDisplayChoicesArePopUpButtons() throws {
        try XCTSkipIf(ShowcaseApp.pad, "the iPad's Settings has a sidebar, not the phone's hub")
        let app = try ShowcaseApp.launch(["MAILCAL_SHOWCASE_SCREEN": "settings"]).input
        openCategory("General", in: app)
        for id in ["settings-appearance", "settings-time-format"] {
            let button = app.buttons[id]
            for _ in 0..<3 where !(button.exists && button.isHittable) { app.swipeUp() }
            XCTAssertTrue(button.waitForExistence(timeout: ShowcaseApp.timeout), "\(id) is not a pop-up button")
        }
        XCTAssertEqual(app.pickerWheels.count, 0, "General draws a wheel")
        reopen("General", in: app, to: "Calendar")
        for id in ["settings-week-start", "settings-horizon"] {
            XCTAssertTrue(app.buttons[id].waitForExistence(timeout: ShowcaseApp.timeout), "\(id) is not a pop-up button")
        }
        XCTAssertEqual(app.pickerWheels.count, 0, "Calendar draws a wheel")
    }

    func testTheDarkBackgroundToggleShowsAChangeAtOnceAndOnReturn() throws {
        try XCTSkipIf(ShowcaseApp.pad, "the iPad's Settings has a sidebar, not the phone's hub")
        let app = try ShowcaseApp.launch(["MAILCAL_SHOWCASE_SCREEN": "settings"]).input
        openCategory("Reading", in: app)
        let toggle = darkBackgroundSwitch(in: app)
        let before = toggle.value as? String
        let target = before == "1" ? "0" : "1"

        // The row's own switch: a tap on the labelled row lands on the label, which does nothing.
        toggle.switches.firstMatch.tap()
        expect(toggle, toRead: target, "the dark background toggle did not follow the change")

        reopen("Reading", in: app)
        expect(
            darkBackgroundSwitch(in: app), toRead: target,
            "the dark background toggle lost the change when the category was opened again"
        )
    }

    /// Opens one category from the iPhone hub.
    ///
    /// By the hub row's whole label, which leads with the name and carries its summary after a
    /// comma: the tab bar under the sheet has a `Calendar` button of its own, in the tree and not
    /// reachable.
    private func openCategory(_ name: String, in app: XCUIApplication) {
        XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: ShowcaseApp.timeout))
        let row = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "\(name), "))
            .firstMatch
        for _ in 0..<3 where !(row.exists && row.isHittable) { app.swipeUp() }
        tap(row)
        XCTAssertTrue(app.navigationBars[name].waitForExistence(timeout: ShowcaseApp.timeout))
    }

    /// Goes back to the hub and opens the category again, or `next` in its place.
    private func reopen(_ name: String, in app: XCUIApplication, to next: String? = nil) {
        tap(app.navigationBars[name].buttons["Settings"])
        openCategory(next ?? name, in: app)
    }

    /// Whether a pop-up button shows `choice`, in its value or, where it carries none, its label.
    private func shows(_ element: XCUIElement, _ choice: String) -> Bool {
        element.value as? String == choice || element.label.contains(choice)
    }

    /// The labelled switch row, scrolled into view: it sits below the fold on a phone.
    private func darkBackgroundSwitch(in app: XCUIApplication) -> XCUIElement {
        let row = app.switches["Dark background when the app is dark"]
        XCTAssertTrue(row.waitForExistence(timeout: ShowcaseApp.timeout))
        for _ in 0..<3 where !row.switches.firstMatch.isHittable { app.swipeUp() }
        return row
    }

    /// Taps `element` once it is on screen and reachable: a row below the fold exists before a
    /// finger can land on it.
    private func tap(_ element: XCUIElement) {
        XCTAssertTrue(element.waitForExistence(timeout: ShowcaseApp.timeout), "never appeared: \(element)")
        let reachable = XCTNSPredicateExpectation(
            predicate: NSPredicate(format: "isHittable == true"), object: element
        )
        XCTAssertEqual(
            XCTWaiter().wait(for: [reachable], timeout: ShowcaseApp.timeout), .completed,
            "never became reachable: \(element)"
        )
        element.tap()
    }

    /// Waits for the pop-up button `element` to show `choice`, as `expect(_:toRead:_:)` waits.
    private func expect(_ element: XCUIElement, toShow choice: String, _ message: String) {
        let shows = NSPredicate(format: "value == %@ OR label CONTAINS %@", choice, choice)
        let settled = XCTNSPredicateExpectation(predicate: shows, object: element)
        XCTAssertEqual(
            XCTWaiter().wait(for: [settled], timeout: 5), .completed,
            "\(message): shows \(element.label) \(element.value ?? ""), expected \(choice)"
        )
    }

    /// Waits for `element` to read `value`. A control that does not redraw reads the old value
    /// for good, so this times out rather than passing on a read taken mid-animation.
    private func expect(_ element: XCUIElement, toRead value: String, _ message: String) {
        let reads = NSPredicate(format: "value == %@", value)
        let settled = XCTNSPredicateExpectation(predicate: reads, object: element)
        XCTAssertEqual(
            XCTWaiter().wait(for: [settled], timeout: 5), .completed,
            "\(message): reads \(element.value ?? "nothing"), expected \(value)"
        )
    }
}
