// The separate-server form (docs/accounts.md rule 18): setup's step after a connect whose calendar
// server refused the mailbox's password, and its twin on the account's page under the use that
// needs a sign-in of its own. Both draw the core's section, held while Connect runs
// (docs/waiting.md); a refused password is said under the fields with the login kept; the page's
// Cancel folds the form away; and a password the server takes closes the form and moves the use
// to an account of its own, linked to the mailbox, which the page says.
//
// The mailbox is alice's on the Stalwart harness over IMAP; its calendar server is the engine's
// Nextcloud fixture (docker/nextcloud in email-calendar-sync-engine, 127.0.0.1:18082), which
// refuses the harness password as any separate server would. The fixture offers its own sign-in
// first; the password route behind it is what is driven, since its browser sign-in is not.
//
// It runs on `first-run`, a store kept between launches, so it removes every account it finds
// before it starts and every account it made when it ends.

import XCTest

@MainActor
final class SeparateServerFormTests: XCTestCase {
    private let fixture = "http://127.0.0.1:18082"
    private let address = Filter.text("you@example.com").role("AXTextField")
    private let addAccount = Filter.id("settings-add-account")
    private let login = Filter.text("Username or email address").role("AXTextField")
    private let password = Filter.text("Password").role("AXTextField")
    private let connect = Filter.button("Connect")
    private let skip = Filter.button("Skip")
    private let usePassword = Filter.button("Use a password instead")
    private let signInHere = Filter.button("Sign in to this server")
    private let calendar = Filter.text("Calendar").role("AXSwitch")
    private let refused = Filter.textLike("The server didn’t accept this sign-in.")

    func testTheFormIsHeldRefusedCancelledAndClosedOnSetupsStepAndTheAccountsPage() throws {
        let app = try launch()
        do {
            try drive(app)
        } catch {
            // The failure is the one reported, whatever the removal after it meets.
            try? removeEveryAccount(app)
            throw error
        }
        try removeEveryAccount(app)
    }

    private func drive(_ app: App) throws {
        try connectToTheStep(app)
        try assertAWrongPasswordIsHeldThenRefused(app, where: "setup's step", holdsSkip: true)

        // Skip stops using what the server holds, and setup goes on without the step.
        try app.press(skip)
        XCTAssertTrue(try app.goes(connect, timeout: 30), "Skip did not leave the step")
        if try app.appears(.button("Skip for now"), timeout: 10) {
            try app.press(.button("Skip for now"))
        }
        declineToSavePassword(app)

        // The calendar switched back on is refused again, and offers a sign-in of its own.
        try openAlicesMailbox(app)
        try app.toggle(try reveal(calendar, in: app), to: true)
        let offered = try HarnessApp.wait(until: {
            try app.query(signInHere).contains { $0.enabled }
        }, for: 60)
        XCTAssertTrue(offered, "the calendar's row offers no sign-in of its own: \(app.dump())")

        // Cancelled: the action opens the form in its place, and Cancel puts it back.
        try openThePagesForm(app)
        try app.activate(try reveal(.button("Cancel"), in: app))
        XCTAssertTrue(try app.goes(connect, timeout: 10), "Cancel left the form open")
        try app.settle()
        XCTAssertTrue(try reveal(signInHere, in: app).enabled, "Cancel did not put the action back")

        // Refused on the page as on the step.
        try openThePagesForm(app)
        try assertAWrongPasswordIsHeldThenRefused(app, where: "the account's page", holdsSkip: false)

        // Closed: a password the server takes moves the calendar, and the form goes.
        try app.fill(password, "nextcloud-alice-pw")
        try app.press(connect)
        XCTAssertTrue(
            try app.goes(connect, timeout: 60), "a password the server takes did not close the form")
        declineToSavePassword(app)
        try app.wait(
            .text("Signed in separately"), timeout: 10,
            "the page does not say the calendar is now an account of its own")
        XCTAssertTrue(
            try app.exists(.textLike("Your calendar signs in separately from your mail")),
            "the notice does not name the calendar")
        try app.settle()
        XCTAssertTrue(
            try app.exists(.text("Signed in separately")), "the notice went before it was closed")
        try app.press(.button("Close"))
        try app.waitGone(.text("Signed in separately"), timeout: 5, "Close left the notice up")

        XCTAssertFalse(
            try app.appears(signInHere, timeout: 5),
            "the action came back: nothing should wait on a sign-in any more")
        XCTAssertFalse(try app.exists(calendar), "the calendar is still a switch")
        let linked = try reveal(.textLike("From alice").role("AXButton"), in: app)
        XCTAssertTrue(
            linked.label.hasPrefix("Calendar"),
            "the calendar's row does not open the account it now comes from: \(linked)")
    }

    // MARK: Steps

    /// The app on `first-run` with no account, at setup's address field.
    private func launch() throws -> App {
        guard HarnessApp.listening(on: 18082) else {
            throw XCTSkip(
                "the engine's Nextcloud fixture is not up at \(fixture): in email-calendar-sync-engine,"
                    + " docker/nextcloud: docker compose up -d --wait")
        }
        let app = try HarnessApp.launch("first-run", ports: [12993, 12465])
        if try !app.appears(address, timeout: 3) {
            try removeEveryAccount(app)
            if try !app.appears(address, timeout: 5) {
                try app.press(addAccount)
            }
        }
        return app
    }

    /// Sets alice's mailbox up over IMAP with its calendar at the fixture, as far as the step the
    /// fixture's refusal leads to, and takes the password route behind the fixture's own sign-in.
    private func connectToTheStep(_ app: App) throws {
        try app.fill(address, "alice@test.local")
        try app.press(.button("Set up manually"))
        try app.fill(.text("Mail server (e.g. imap.example.com)").role("AXTextField"), "localhost")
        try app.fill(.text("Port").role("AXTextField").index(0), "12993")
        try app.fill(
            .text("Outgoing server, SMTP (e.g. smtp.example.com)").role("AXTextField"), "localhost")
        try app.fill(.text("Port").role("AXTextField").index(1), "12465")
        try app.fill(
            .text("Calendar server, CalDAV URL").role("AXTextField"), "\(fixture)/remote.php/dav/")
        try app.fill(password, "harness-alice-pw")
        try app.press(connect.enabled(true))

        try app.wait(
            .textLike("on a separate server"), timeout: 60,
            "rule 18: a calendar whose server refused the mailbox's password leads to the step")
        try choosePasswordIfOffered(app)
    }

    /// iOS offers to keep a password typed into a form that then goes away (kept, by
    /// docs/onboarding.md). Its sheet is the system's, out of the agent's reach, and covers the
    /// app until answered. It comes up to several seconds after the form has gone, later on an
    /// iPad than on an iPhone.
    private func declineToSavePassword(_ app: App, within seconds: TimeInterval = 10) {
        let notNow = app.input.sheets["Save Password?"].buttons["Not Now"]
        if seconds > 0 ? notNow.waitForExistence(timeout: seconds) : notNow.exists { notNow.tap() }
    }

    /// The action under the calendar's row, and the form it opens.
    private func openThePagesForm(_ app: App) throws {
        try app.activate(try reveal(signInHere, in: app))
        try choosePasswordIfOffered(app)
        try app.wait(connect, timeout: 10, "the action opened no form")
        XCTAssertFalse(try app.exists(signInHere), "the action stayed beside its own form")
    }

    /// The fixture is Nextcloud, so its sign-in leads and the password waits behind it. On the
    /// page the form opens below the fold, and on an iPhone the field the link brings is still
    /// below it once pressed, out of the tree, so the page is scrolled until the field shows: a
    /// third of the screen at a time, held before letting go, since a swipe flings it past the
    /// form.
    private func choosePasswordIfOffered(_ app: App) throws {
        // Until the form has come in, the screen it replaces may still hold a password field.
        try app.settle()
        for _ in 0..<8 {
            if try app.exists(password) { break }
            if try app.exists(usePassword) {
                try app.press(usePassword)
                try app.settle()
                continue
            }
            let from = app.input.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.7))
            let to = app.input.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.35))
            from.press(forDuration: 0.1, thenDragTo: to, withVelocity: .default,
                       thenHoldForDuration: 0.3)
            try app.settle()
        }
        try app.wait(password, timeout: 10, "the form drew no password field")
        try reveal(connect, in: app)
    }

    /// Connects with a password the fixture refuses, and asserts what docs/waiting.md asks: the
    /// fields and Connect held while it runs, then the refusal said with the login kept.
    private func assertAWrongPasswordIsHeldThenRefused(
        _ app: App, where surface: String, holdsSkip: Bool
    ) throws {
        try app.fill(login, "alice")
        try app.fill(password, "not-alices-password")
        try app.press(
            connect.enabled(true), timeout: 5, "\(surface): a login and password did not let Connect go")

        // Sampled until the answer is drawn: the fixture takes a moment to refuse a password.
        var held = false
        var skipHeld = false
        let answered = try HarnessApp.wait(until: {
            if try app.exists(refused) { return true }
            let fields = try app.query(login) + app.query(password)
            if !fields.isEmpty, fields.allSatisfy({ !$0.enabled }),
               try app.query(connect).allSatisfy({ !$0.enabled }) {
                held = true
                if try app.query(skip).contains(where: { !$0.enabled }) { skipHeld = true }
            }
            return false
        }, for: 30)
        XCTAssertTrue(held, "\(surface): the fields and Connect were not held while Connect ran")
        if holdsSkip {
            XCTAssertTrue(skipHeld, "\(surface): Skip was not held while Connect ran")
        }
        XCTAssertTrue(answered, "\(surface): a refused password was not said: \(app.dump())")
        XCTAssertEqual(try app.wait(login).value, "alice", "\(surface): the login was not kept")
        XCTAssertTrue(
            try HarnessApp.wait(until: { try app.query(connect).contains { $0.enabled } }, for: 5),
            "\(surface): Connect was not let go after the refusal")
    }

    // MARK: Accounts

    /// Alice's IMAP account's page in Settings → Accounts.
    private func openAlicesMailbox(_ app: App) throws {
        try openAccounts(app)
        var row: Element?
        let listed = try HarnessApp.wait(until: {
            row = try app.query(.id("settings-account-alice@test.local"))
                .first { $0.label.contains(", IMAP ·") }
            return row != nil
        })
        XCTAssertTrue(listed, "alice's IMAP account is not listed: \(app.dump())")
        try app.activate(try XCTUnwrap(row))
        try app.settle()
    }

    /// Settings → Accounts, from wherever the app is: an account's page, the list itself when
    /// setup was opened from it, or the mailbox.
    private func openAccounts(_ app: App) throws {
        for attempt in 0..<4 {
            if try app.appears(addAccount, timeout: 3) { return }
            guard try app.exists(.id("BackButton")) else { break }
            // A Back that took the app nowhere was taken by the sheet (see below).
            if attempt > 0, ShowcaseApp.pad { declineUnreadableSavePassword(app) }
            try ShowcaseApp.back(app)
        }
        declineToSavePassword(app, within: 0)
        do {
            try HarnessApp.openSettings("Accounts", landed: addAccount, in: app)
        } catch {
            guard ShowcaseApp.pad else { throw error }
            // On an iPad the sheet waits for the next presentation, Settings itself, and takes
            // the taps meant for its sidebar. There XCUITest cannot read it either, so its Not
            // Now is pressed where the sheet draws it, once Settings is up and taps are lost.
            declineUnreadableSavePassword(app)
            let sidebar = try app.wait(.text("Sidebar"), "Settings has no sidebar")
            // A tap while the sheet is still leaving is lost, so the row is tapped until it opens.
            for _ in 0..<3 {
                try app.tap(try app.wait(.text("Accounts").under(sidebar), "no Accounts in Settings"))
                if try app.appears(addAccount, timeout: 3) { return }
            }
            try app.wait(addAccount, timeout: 1, "Settings → Accounts did not open")
        }
    }

    /// The sheet is a fixed card centred in the window, its Not Now 74 points left of the centre
    /// and 96 below, on an iPhone and an iPad alike.
    private func declineUnreadableSavePassword(_ app: App) {
        let window = app.input.windows.firstMatch.frame
        app.input.coordinate(withNormalizedOffset: .zero)
            .withOffset(CGVector(dx: window.midX - 74, dy: window.midY + 96)).tap()
    }

    /// Removes every account the list holds, ending where the app goes once it holds none.
    private func removeEveryAccount(_ app: App) throws {
        for _ in 0..<4 {
            // Once the last account goes, setup's first screen replaces Settings; it is drawn,
            // dropped and drawn again while that happens, so it is waited for, not read once.
            try app.settle()
            if try app.appears(address, timeout: 3) { return }
            try openAccounts(app)
            let rows = try app.query(.role("AXButton")).filter {
                $0.id?.hasPrefix("settings-account-") == true
            }
            guard let row = rows.first else { return }
            try app.activate(row)
            try app.settle()
            // A calendar account's page is rebuilt as its first sync lands, which retires the
            // button found a moment before; it is found again.
            for attempt in 1...3 {
                do {
                    try app.activate(try reveal(.button("Remove account…"), in: app))
                    break
                } catch let refusal as AgentRefusal where refusal.code == "not-showing" && attempt < 3 {
                    try app.settle()
                }
            }
            try app.wait(.text("Remove account?"), "removing asked nothing")
            try app.press(.button("Remove"))
            try app.settle()
            _ = try HarnessApp.wait(until: {
                try app.exists(self.addAccount) || app.exists(self.address)
            })
        }
    }

    /// The element `filter` matches, scrolling the page until it is on screen: the page is a lazy
    /// list, which builds a row only once it is scrolled to and may keep it once scrolled past.
    /// Down the page first, then back up.
    @discardableResult
    private func reveal(_ filter: Filter, in app: App) throws -> Element {
        for attempt in 0..<14 {
            if let element = try app.query(filter).first(where: \.showing) { return element }
            if attempt < 6 { app.input.swipeUp() } else { app.input.swipeDown() }
            try app.settle()
        }
        return try app.wait(filter, timeout: 1, "could not scroll to \(filter)")
    }
}
