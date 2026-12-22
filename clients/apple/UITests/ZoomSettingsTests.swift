// Settings → Videoconferencing's Zoom section (docs/conferencing.md rule 17, docs/settings.md
// Videoconferencing) in the running app: drawn between the accounts that make meetings and the
// Jitsi server, with Connect Zoom, in a build that carries a Zoom client id (BUILDING.md). A build
// without one, and with no Zoom account connected, draws no section, so there this has nothing to
// see and skips. Nothing here presses Connect Zoom, which opens Zoom's own page.

import UIKit
import XCTest

@MainActor
final class ZoomSettingsTests: XCTestCase {
    private let connect = Filter.id("settings-zoom-connect").role("AXButton")

    func testZoomSitsAboveTheJitsiServerWithConnectZoom() throws {
        let app = try SettingsCategories.open("Videoconferencing")
        let jitsi = try SettingsCategories.reveal(.text("Jitsi server"), in: app)
        try XCTSkipUnless(try app.exists(connect), "this build carries no Zoom client id")

        let zoom = try app.wait(.text("Zoom"), "Connect Zoom is drawn without its heading")
        let zoomTop = try XCTUnwrap(try app.read(zoom).frame?.minY)
        let jitsiTop = try XCTUnwrap(try app.read(jitsi).frame?.minY)
        XCTAssertLessThan(zoomTop, jitsiTop, "the Zoom section is not above the Jitsi server")
        try app.wait(connect.enabled(true), "Connect Zoom is held with no sign-in out")
    }
}
