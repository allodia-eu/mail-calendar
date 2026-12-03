// The shape the calendar opens in (`docs/calendar.md`): three days on a phone, the week on a tablet.
//
// The core decides it per device class and persists it; the client draws whatever the core's
// display settings say. A client that renders before it has read them draws the placeholder's week
// on every device, and the core's own tests stay green, so the check has to look at the grid.

import XCTest

@MainActor
final class CalendarOpeningTests: XCTestCase {
    func testTheCalendarOpensInTheDevicesShape() throws {
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try app.wait(.text("09").role("AXStaticText").hidden(), "the calendar grid did not come up")

        // The columns a person sees, left to right. The agent reports a heading that only overhangs
        // the screen's edge, the day before the first under the time gutter, so a heading counts
        // when its centre is on screen.
        let width = app.input.windows.firstMatch.frame.width
        let onScreen = try weekdays.flatMap { try app.query(.text($0).role("AXStaticText")) }
            .compactMap { heading in heading.frame.map { (heading.label, $0.midX) } }
            .filter { (0..<width).contains($0.1) }
            .sorted { $0.1 < $1.1 }
            .map(\.0)
        if ShowcaseApp.pad {
            XCTAssertEqual(onScreen.count, 7, "a tablet opens on the week, saw \(onScreen)")
        } else {
            XCTAssertEqual(onScreen.count, 3, "a phone opens on three days, saw \(onScreen)")
            XCTAssertEqual(onScreen.first, today, "a phone's three days start today")
        }
    }

    private let weekdays = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]

    /// Today's short weekday, as the headings write it in English.
    private var today: String {
        let format = DateFormatter()
        format.locale = Locale(identifier: "en_GB")
        format.dateFormat = "EEE"
        return format.string(from: Date())
    }
}
