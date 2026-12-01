// What the account setup form asks for once an IMAP server has answered (docs/mail-oauth.md rules
// 2, 3 and 8), against the servers of the local harness ("Signing in to an IMAP account" in
// docker/stalwart/README.md):
//
//   alice@localhost, detected              sign in, with the password behind "Use a password instead"
//   any address at localhost:12995         only pre-registered apps, with the password field
//   alice@test.local at localhost:12993    the same answer (the seeded server)
//   a listener that never answers          the password field, once the core gives up
//
// The form is reached from the welcome screen, or from Settings once the store holds an account;
// nothing here connects: Connect is never pressed. The sign-in is pressed once, with the harness's
// HTTPS front stopped so discovery fails before any browser opens (a working front opens
// `ASWebAuthenticationSession`, which stays by hand along with Cancel while a sign-in is out).
//
// The simulator cannot run docker, so the front is stopped through `FrontSwitch`: marker files that
// `test-ui.sh` answers. Without that, the failed-sign-in test skips, saying so.
//
// A detected server is carried into the manual form with its host, port and security
// (docs/account-autodetect.md rule 11). The harness's autoconfig names SSL for both servers and
// serves no STARTTLS answer, so a detected STARTTLS is not driven.

import Darwin
import XCTest

@MainActor
final class ImapSignInHarnessTests: XCTestCase {
    private let address = Filter.text("you@example.com").role("AXTextField")
    private let signIn = Filter.button("Sign in with your provider")
    private let usePassword = Filter.button("Use a password instead")
    private let password = Filter.text("Password").role("AXTextField")
    private let connect = Filter.button("Connect")
    private let checking = Filter.textLike("Checking how you can sign in")
    private let registration = Filter.textLike(
        "This provider only allows apps it has registered in advance")
    private let failure = Filter.textLike(
        "Signing in didn't work. You can connect with a password instead.")

    private func launch() throws -> App {
        let app = try HarnessApp.launch("first-run", ports: [12993, 12995, 443])
        // A store that already holds an account opens on its mailbox: add one from Settings.
        if try !app.appears(address, timeout: 3) {
            let add = Filter.id("settings-add-account")
            try HarnessApp.openSettings("Accounts", landed: add, in: app)
            try app.press(add)
        }
        return app
    }

    /// Rule 2 and rule 8: nothing credential-shaped before the answer, a sign-in that leads, and
    /// the password behind its own control.
    func testAServerOfferingBothLeadsWithTheSignInAndKeepsThePasswordBehindIt() throws {
        let app = try launch()
        try app.fill(address, "alice@localhost")
        try app.press(.button("Continue"))
        try watchUntilOffered(app)

        XCTAssertTrue(try app.exists(usePassword), "a server that also takes a password offers it")
        XCTAssertFalse(try app.exists(password), "the password is drawn beside a sign-in that leads")
        XCTAssertFalse(try app.exists(connect), "Connect is offered with no password field")

        try app.press(usePassword)
        try app.wait(password, "Use a password instead drew no password field")
        XCTAssertTrue(try app.exists(connect), "choosing the password route draws Connect")
        XCTAssertTrue(try app.exists(signIn), "the sign-in left once a password was chosen")
        XCTAssertFalse(try app.exists(usePassword), "the control that drew the field has nothing left to do")
    }

    func testTheManualFormAtAServerWithNoAutoconfigSaysOnlyPreRegisteredApps() throws {
        let app = try launch()
        try openManualForm(app, address: "anyone@example.org", port: "12995")
        try assertRegistrationNeeded(app)
    }

    func testTheSeededServerAnswersThePreRegisteredAppsToo() throws {
        let app = try launch()
        try openManualForm(app, address: "alice@test.local", port: "12993")
        try assertRegistrationNeeded(app)
    }

    /// A port that completes the handshake and then says nothing: once the core's deadline has
    /// passed the form is the password field and nothing else (rule 7).
    func testAServerThatNeverAnswersLeavesThePasswordField() throws {
        let listener = try SilentListener()
        defer { listener.close() }
        let app = try launch()
        try openManualForm(app, address: "alice@test.local", port: String(listener.port))

        // The deadline is 10 s; a question still out after it would be a hung form.
        let moved = try HarnessApp.wait(until: {
            try app.exists(signIn) || app.exists(registration)
        }, for: 16)
        XCTAssertFalse(moved, "a server that never answered drew an answer")
        XCTAssertTrue(try app.exists(password), "the password field is not there")
        XCTAssertFalse(try app.exists(checking), "the form is still asking")
    }

    /// Rule 7: a sign-in that failed brings the password field back, and says why.
    func testAFailedSignInSaysSoAndHandsThePasswordFieldBack() throws {
        let app = try launch()
        try app.fill(address, "alice@localhost")
        try app.press(.button("Continue"))
        try watchUntilOffered(app)

        try FrontSwitch.stop()
        defer { FrontSwitch.start() }
        try app.press(signIn)
        try app.wait(failure, timeout: 30, "a failed sign-in did not say so")
        try app.wait(password, "a failed sign-in did not bring the password field back")
        XCTAssertTrue(try app.exists(connect), "Connect did not come with the field")
    }

    /// The detected servers carried into the manual form as a bare host and a port each, with the
    /// detected security selected (docs/account-autodetect.md rule 11). The harness's autoconfig
    /// names SSL for both; it serves no STARTTLS server.
    func testSetUpManuallyKeepsTheDetectedHostPortAndSecurity() throws {
        let app = try launch()
        try app.fill(address, "alice@localhost")
        try app.press(.button("Continue"))
        try watchUntilOffered(app)
        try app.press(.button("Set up manually"))

        let imapHost = try app.wait(.text("Mail server (e.g. imap.example.com)").role("AXTextField"))
        XCTAssertEqual(imapHost.value, "localhost")
        let smtpHost = try app.wait(
            .text("Outgoing server, SMTP (e.g. smtp.example.com)").role("AXTextField"))
        XCTAssertEqual(smtpHost.value, "localhost")
        let ports = try app.waitAll(.text("Port").role("AXTextField"))
            .sorted { ($0.frame?.minY ?? 0) < ($1.frame?.minY ?? 0) }
        XCTAssertEqual(ports.map(\.value), ["12995", "12467"])
        let security = try app.waitAll(.textLike("SSL/TLS").role("AXButton"))
        XCTAssertEqual(security.count, 2, "both servers show the detected SSL/TLS: \(app.dump())")
    }

    // MARK: Steps

    /// Polls every frame from the detected card's arrival until the offer is up, and fails on any
    /// frame that draws a credential first: the claim is about every frame, not where it ends.
    private func watchUntilOffered(_ app: App) throws {
        var early: String?
        let offered = try HarnessApp.wait(until: {
            if try app.exists(signIn) { return true }
            for (name, filter) in [("Password", password), ("Connect", connect)]
            where try app.exists(filter) {
                early = "\(name)\n\(app.dump())"
                return true
            }
            return false
        }, for: 40)
        XCTAssertNil(early, "\(early ?? "") was drawn before the server answered (rules 2 and 8)")
        XCTAssertTrue(offered, "the detected card never offered the sign-in")
    }

    private func openManualForm(_ app: App, address typed: String, port: String) throws {
        try app.fill(address, typed)
        try app.press(.button("Set up manually"))
        try app.fill(.text("Mail server (e.g. imap.example.com)").role("AXTextField"), "localhost")
        try app.fill(.text("Port").role("AXTextField").index(0), port)
    }

    private func assertRegistrationNeeded(_ app: App) throws {
        try app.wait(registration, timeout: 30, "the manual form did not say only pre-registered apps")
        XCTAssertTrue(
            try app.exists(password), "a provider closed to this app still takes a password here")
        XCTAssertFalse(try app.exists(signIn), "there is no sign-in this app can start")
        XCTAssertFalse(try app.exists(checking), "the form is still asking")
    }
}

/// A loopback listener that accepts nothing: the kernel completes the client's handshake from the
/// backlog and the client then waits for a greeting that never comes.
private final class SilentListener {
    let port: UInt16
    private let descriptor: Int32

    init() throws {
        let descriptor = Darwin.socket(AF_INET, SOCK_STREAM, 0)
        var address = sockaddr_in()
        address.sin_family = sa_family_t(AF_INET)
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        let bound = withUnsafePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(descriptor, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard descriptor >= 0, bound == 0, Darwin.listen(descriptor, 8) == 0 else {
            throw XCTSkip("could not open a listener on the loopback")
        }
        var assigned = sockaddr_in()
        var length = socklen_t(MemoryLayout<sockaddr_in>.size)
        _ = withUnsafeMutablePointer(to: &assigned) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { getsockname(descriptor, $0, &length) }
        }
        self.descriptor = descriptor
        port = UInt16(bigEndian: assigned.sin_port)
    }

    func close() { Darwin.close(descriptor) }
}

/// Stops and starts the harness's HTTPS front, which a simulator cannot do itself: it drops a
/// request file where `test-ui.sh` is watching and waits for the answer.
@MainActor
private enum FrontSwitch {
    private static var directory: String {
        let home = ProcessInfo.processInfo.environment["SIMULATOR_HOST_HOME"] ?? NSHomeDirectory()
        return "\(home)/Library/Caches/mailcal-agent"
    }

    static func stop() throws {
        guard ProcessInfo.processInfo.environment["MAILCAL_FRONT_SWITCH"] == "1" else {
            throw XCTSkip(
                "nothing answers front requests: run this through clients/apple/Scripts/test-ui.sh,"
                    + " without --parallel")
        }
        request("stop")
        guard wait(for: "stop") else {
            start()
            throw XCTSkip("test-ui.sh did not answer the request to stop the front")
        }
    }

    /// Returns once the front accepts connections again, so the next test's detection finds it.
    static func start() {
        request("start")
        _ = wait(for: "start")
        _ = try? HarnessApp.wait(until: { HarnessApp.listening(on: 443) }, for: 30)
    }

    private static func request(_ verb: String) {
        let answered = "\(directory)/front-\(verb).done"
        if FileManager.default.fileExists(atPath: answered) {
            try? FileManager.default.removeItem(atPath: answered)
        }
        FileManager.default.createFile(atPath: "\(directory)/front-\(verb)", contents: nil)
    }

    private static func wait(for verb: String) -> Bool {
        let deadline = Date().addingTimeInterval(30)
        while Date() < deadline {
            if FileManager.default.fileExists(atPath: "\(directory)/front-\(verb).done") { return true }
            RunLoop.current.run(until: Date().addingTimeInterval(0.25))
        }
        return false
    }
}
