// Launching against the local harness rather than the showcase, and reaching a Settings category
// from the mailbox there. A class that needs it skips, saying why, without `scripts/dev/harness.sh
// up` or the certificate `test-ui.sh` hands the runner.

import Darwin
import XCTest

@MainActor
enum HarnessApp {
    /// Launches on the dev account `account` (`MAILCAL_DEV_ACCOUNT`) once the harness answers on
    /// every port in `ports`.
    static func launch(_ account: String, ports: [UInt16]) throws -> App {
        guard let ca = ProcessInfo.processInfo.environment["MAILCAL_EXTRA_CA"] else {
            throw XCTSkip(
                "no harness certificate: scripts/dev/harness.sh certs writes it, and "
                    + "clients/apple/Scripts/test-ui.sh hands it to the app")
        }
        for port in ports where !listening(on: port) {
            throw XCTSkip("the harness is not up on port \(port): scripts/dev/harness.sh up")
        }
        let app = try ShowcaseApp.launch(
            ["MAILCAL_DEV_ACCOUNT": account, "MAILCAL_EXTRA_CA": ca], args: [])
        // A simulator that has never opened this store starts on the welcome screen. The launch
        // screen holds no button while the core opens, so the first button drawn is the welcome
        // screen's or the mailbox's.
        try app.wait(.role("AXButton"), "the app did not get past its launch screen")
        if try app.exists(.button("Get started")) {
            try app.press(.button("Get started"))
        }
        return app
    }

    /// Settings' category `category`, from the mailbox, whichever Settings screen the app restores:
    /// done once `landed` is on screen.
    static func openSettings(_ category: String, landed: Filter, in app: App) throws {
        try ShowcaseApp.showMailbox(app)
        if !ShowcaseApp.pad {
            try app.press(.button(ShowcaseApp.folders))
        } else if try !app.appears(.button("Settings"), timeout: 3) {
            // In portrait the split view starts with its sidebar, and Settings in it, hidden.
            let toggles = try app.query(.id("ToggleSidebar")) + app.query(.button("Show Sidebar"))
            try app.activate(try XCTUnwrap(toggles.first, "no way to show the sidebar"))
        }
        // The Settings stack's back button is in the tree under the same name.
        let settings = try app.waitAll(.button("Settings"), "the folder list has no Settings")
            .first { $0.id != "BackButton" }
        try app.activate(try XCTUnwrap(settings, "the folder list has no Settings"))
        try app.wait(.button("Done"), "Settings did not open")

        // Settings opens on the screen it was last left on, which may be deeper than the category,
        // and the hub draws its rows lazily, so the category's row is there only once scrolled to.
        let deadline = Date().addingTimeInterval(ShowcaseApp.timeout)
        while try !app.appears(landed, timeout: 1), Date() < deadline {
            if let back = try app.query(.id("BackButton")).first, back.label != "Settings" {
                try app.tap(back)
            } else if let row = try row(category, in: app) {
                try app.tap(row)
            } else {
                app.input.swipeUp()
            }
        }
        try app.wait(landed, timeout: 1, "Settings → \(category) did not open")
    }

    /// A category's row: the iPhone hub's reads its summary after the name, the iPad sidebar's is
    /// the name alone.
    private static func row(_ category: String, in app: App) throws -> Element? {
        try app.query(.textLike(category)).first {
            $0.label == category || ($0.role == "AXButton" && $0.label.hasPrefix("\(category), "))
        }
    }

    /// Whether something on this Mac accepts a connection on `port`: a simulator shares its
    /// loopback.
    static func listening(on port: UInt16) -> Bool {
        let socket = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        guard socket >= 0 else { return false }
        defer { close(socket) }
        var address = sockaddr_in()
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = port.bigEndian
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        return withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                connect(socket, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) == 0
            }
        }
    }

    /// Whether `condition` holds within `seconds`, asked every quarter second.
    static func wait(
        until condition: () throws -> Bool, for seconds: TimeInterval = ShowcaseApp.timeout
    ) throws -> Bool {
        let deadline = Date().addingTimeInterval(seconds)
        while Date() < deadline {
            if try condition() { return true }
            RunLoop.current.run(until: Date().addingTimeInterval(0.25))
        }
        return try condition()
    }
}
