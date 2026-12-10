// The event editor's column of section glyphs on an iPhone: every row but the title leads with its
// section's glyph or is indented past that column, so the rows' content lines up. The glyphs are
// decorative and hidden from VoiceOver, so the test reads the column from where the content starts.

import XCTest

@MainActor
final class EventEditorIconTests: XCTestCase {
    func testRowsButTheTitleAreIndentedPastTheGlyphColumn() throws {
        try XCTSkipIf(ShowcaseApp.pad, "asserted on the iPhone's editor")
        let app = try ShowcaseApp.launch(["MAILCAL_CALENDAR": "1"])
        try app.wait(.button("New Event"), "the calendar did not come up")
        try app.press(.button("New Event"))

        let fields = try app.waitAll(.role("AXTextField"), "the editor has no fields")
            .compactMap(\.frame)
            .sorted { $0.minY < $1.minY }
        let title = try XCTUnwrap(fields.first, "the editor has no title field")
        let start = try XCTUnwrap(app.wait(.text("Start").role("AXStaticText")).frame)
        XCTAssertGreaterThanOrEqual(
            start.minX - title.minX, 30, "Start is not indented past the glyph column")

        let location = try XCTUnwrap(fields.first { $0.minY > start.maxY }, "no field below Start")
        XCTAssertEqual(location.minX, start.minX, accuracy: 4, "the location field is not in line with Start")
    }
}
