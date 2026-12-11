// Today in the calendar's header (docs/calendar.md §3). On an iPad, `‹ Today ›` at the leading end,
// always shown and enabled, which still moves something with today in view, and a period title the
// bar never cuts short. On an iPhone, today's date in a glyph beside New Event, shown only while today
// is out of view. The showcase's clock is pinned at 09:41, so "the current time in view" is the
// ruler's `09` on screen.

import XCTest

@MainActor
final class CalendarTodayTests: XCTestCase {
    private let today = Filter.button("Back to today")

    func testTodayLeadsTheIPadHeaderAndIsEnabledWithTodayInView() throws {
        try XCTSkipUnless(ShowcaseApp.pad, "an iPhone shows Today only while today is out of view")
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try app.wait(hour("09"), "the calendar grid did not come up")
        let button = try app.wait(today, "there is no Today button")
        XCTAssertTrue(button.enabled, "Today is disabled with today in view")
        let todayX = try XCTUnwrap(button.frame?.minX)
        let newEvent = try XCTUnwrap(app.wait(.button("New Event")).frame?.minX)
        XCTAssertLessThan(todayX, newEvent, "Today is not before the trailing items")
        let width = app.input.windows.firstMatch.frame.width
        XCTAssertLessThan(todayX, width / 2, "Today is not at the leading end")
        let previous = try XCTUnwrap(app.wait(.button("Previous week")).frame?.minX)
        let next = try XCTUnwrap(app.wait(.button("Next week")).frame?.minX)
        XCTAssertLessThan(previous, todayX, "the arrows do not frame Today: ‹ Today ›")
        XCTAssertLessThan(todayX, next, "the arrows do not frame Today: ‹ Today ›")
    }

    func testTheIPadMonthTitleIsNotCutShort() throws {
        try XCTSkipUnless(ShowcaseApp.pad, "an iPhone's title is the bar's own")
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try app.wait(.button("New Event"), "the calendar did not come up")
        try choose("Month", in: app)
        // The showcase's clock keeps today's date, so the month is this one, as the app writes it.
        let format = DateFormatter()
        format.locale = Locale(identifier: "en")
        format.setLocalizedDateFormatFromTemplate("MMMM yyyy")
        let month = format.string(from: Date())
        let title = try XCTUnwrap(app.wait(.text(month).role("AXStaticText"), "no title \(month)").frame)
        // Cut short, a title is a letter and an ellipsis; whole, the headline font gives each
        // character well over six points.
        XCTAssertGreaterThan(
            title.width, CGFloat(month.count * 6), "the month's title is cut short beside ‹ Today ›"
        )
        let next = try XCTUnwrap(app.wait(.button("Next month")).frame)
        XCTAssertGreaterThanOrEqual(title.minX, next.maxX, "the month's title overlaps ‹ Today ›")
    }

    func testThePhoneShowsTodayOnlyWhileTodayIsOutOfView() throws {
        try XCTSkipIf(ShowcaseApp.pad, "an iPad always shows Today")
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try app.wait(hour("09"), "the calendar grid did not come up")
        try app.settle()
        XCTAssertFalse(try app.exists(today), "Today is shown with today in view")

        for _ in 0..<2 { app.input.swipeLeft() }
        try app.settle()
        let button = try app.wait(today, "Today did not appear with today out of view")
        let todayX = try XCTUnwrap(button.frame?.minX)
        let width = app.input.windows.firstMatch.frame.width
        XCTAssertGreaterThan(todayX, width / 2, "Today is not at the trailing end, beside New Event")

        try app.press(today)
        try app.settle()
        XCTAssertTrue(try app.goes(today), "Today stayed with today back in view")
        XCTAssertTrue(try onScreen(hour("09"), in: app), "Today did not bring the current time back")
    }

    func testTodayBringsTheCurrentTimeBackIntoView() throws {
        try XCTSkipUnless(ShowcaseApp.pad, "with today's column in view an iPhone shows no Today")
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try app.wait(hour("09"), "the calendar grid did not come up")
        XCTAssertTrue(try onScreen(hour("09"), in: app), "the grid did not open on the current time")

        for _ in 0..<3 { app.input.swipeUp() }
        try app.settle()
        XCTAssertFalse(try onScreen(hour("09"), in: app), "the swipes did not scroll the grid away from 09:00")

        try app.press(today)
        try app.settle()
        XCTAssertTrue(try onScreen(hour("09"), in: app), "Today did not bring the current time back into view")
    }

    func testTodayScrollsTheAgendaBackToToday() throws {
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try app.wait(.button("New Event"), "the calendar did not come up")
        try app.settle()
        try choose("Agenda", in: app)
        let marker = Filter.textLike("Design sync").hidden()
        let resting = try XCTUnwrap(app.wait(marker, "the agenda did not list the design sync").frame?.minY)

        for _ in 0..<3 { app.input.swipeUp() }
        try app.settle()
        // A list draws only the rows near the screen, so a row scrolled well away is gone.
        let scrolled = try app.query(marker).first?.frame?.minY
        try XCTSkipIf(scrolled.map { abs($0 - resting) < 2 } ?? false, "the agenda is too short to scroll")

        try app.press(today)
        try app.settle()
        // Today's row lands at the top of the visible list; the list's own top margin may stay
        // scrolled under the bar, so this is near where it opened rather than exactly there.
        let back = try XCTUnwrap(app.wait(marker, timeout: 5, "Today did not scroll the agenda back").frame?.minY)
        XCTAssertEqual(back, resting, accuracy: 40, "Today did not scroll the agenda back to today")
        if !ShowcaseApp.pad {
            XCTAssertTrue(try app.goes(today), "Today stayed with the agenda back on today")
        }
    }

    /// Picks a shape: from the bar's picker where it is drawn, from the More menu where it is not.
    private func choose(_ shape: String, in app: App) throws {
        if try app.exists(.button(shape)) {
            try app.press(.button(shape))
        } else {
            let picker = try app.query(.textLike("View, ").role("AXButton"))
                .first { $0.label.hasPrefix("View, ") }
            let menu = try picker ?? app.wait(.button("More actions"))
            try app.choose(.button(shape), from: menu)
        }
        try app.settle()
    }

    /// An hour of the pinned ruler, off screen included (`CalendarPinchTests.hour`).
    private func hour(_ label: String) -> Filter {
        .text(label).role("AXStaticText").hidden()
    }

    /// Whether the element's centre is inside the window, below the bars at the top.
    private func onScreen(_ filter: Filter, in app: App) throws -> Bool {
        guard let frame = try app.query(filter).first?.frame else { return false }
        let window = app.input.windows.firstMatch.frame
        return frame.midY > 100 && frame.midY < window.height
    }
}
