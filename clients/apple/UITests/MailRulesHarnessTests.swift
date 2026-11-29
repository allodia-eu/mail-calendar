// Settings → Rules against the harness's ManageSieve (docs/mail-rules.md rules 5, 8, 9, 12 to 18
// and 21): alice over IMAP (`stalwart-imap`), whose rules are a Sieve script on the server. A rule
// is added, switched off, moved, edited and deleted, each change written to the server and read
// back. The showcase keeps no rules, so this needs the harness (`scripts/dev/harness.sh up`) and
// skips, saying why, without it.
//
// Each run names its rules afresh and deletes them again, and first deletes any a failed run left.

import XCTest

@MainActor
final class MailRulesHarnessTests: XCTestCase {
    private let new = Filter.id("rules-new").role("AXButton")
    private let prefix = "UI rule"

    func testARuleIsAddedSwitchedOffMovedEditedAndDeleted() throws {
        let app = try HarnessApp.launch("stalwart-imap", ports: [12993, 12190])
        try HarnessApp.openSettings("Rules", landed: .id("rules-account"), in: app)
        try app.wait(new.enabled(true), timeout: 30, "the rules were never listed")
        try deleteLeftovers(app)

        let stamp = String(Int(Date().timeIntervalSince1970) % 100_000)
        let first = "\(prefix) A \(stamp)"
        let second = "\(prefix) B \(stamp)"
        try add(first, from: "first@test.local", in: app)
        try add(second, from: "second@test.local", in: app)
        XCTAssertLessThan(try top(first, app), try top(second, app), "a new rule is added after the others")

        // Switched off, and still off once the write has been read back. ("Off" beside the title is
        // drawn for the eye; the switch says it to assistive technology.)
        try app.toggle(try app.wait(switchOf(first)), to: false)
        XCTAssertTrue(
            try HarnessApp.wait(until: { try app.wait(switchOf(first)).active == false }),
            "the switch did not stay off")
        try app.settle()
        XCTAssertEqual(try app.wait(switchOf(first)).active, false, "the rule came back on")

        // Moved down: the server's order changes, and the rows with it.
        try press("Move down", on: first, in: app)
        XCTAssertTrue(
            try HarnessApp.wait(until: { try self.top(second, app) < self.top(first, app) }),
            "Move down did not move the rule")

        // Edited: the editor opens on it, and Save writes the new name.
        let renamed = "\(prefix) C \(stamp)"
        try press("Edit", on: second, in: app)
        try app.wait(.text("Edit rule"), "the editor did not open")
        try app.fill(.id("rule-editor-name").role("AXTextField"), renamed)
        try save(app)
        try app.wait(switchOf(renamed), timeout: 30, "the renamed rule is not listed")
        XCTAssertFalse(try app.exists(switchOf(second)), "the old name is still listed")

        try delete(first, in: app)
        try delete(renamed, in: app)
    }

    /// The editor's Save refuses until the rule has a value and its folder action a folder, and is
    /// drawn held once it has been held `held_look_after_ms()` (docs/waiting.md rule 8): a keystroke
    /// that leaves it held does not bring its usual look back.
    func testSaveIsHeldUntilTheRuleIsComplete() throws {
        let app = try HarnessApp.launch("stalwart-imap", ports: [12993, 12190])
        try HarnessApp.openSettings("Rules", landed: .id("rules-account"), in: app)
        try app.press(new.enabled(true), timeout: 30)
        let save = Filter.id("rule-editor-save").role("AXButton")
        XCTAssertTrue(
            try HarnessApp.wait(until: { try !app.wait(save).enabled }, for: 5),
            "Save is offered for an empty rule")
        try app.fill(.id("rule-editor-condition-0-value-0").role("AXTextField"), "held@test.local")
        XCTAssertFalse(try app.wait(save).enabled, "a keystroke drew Save usable again")
        try app.wait(.textLike("When: From contains held@test.local"), "the preview does not say the rule")
        try chooseFolder("Inbox", in: app)
        XCTAssertTrue(
            try HarnessApp.wait(until: { try app.wait(save).enabled }), "Save stays held for a whole rule")
        try app.press(.id("rule-editor-cancel").role("AXButton"))
        try app.waitGone(save, timeout: ShowcaseApp.timeout, "Cancel left the editor open")
    }

    // MARK: Steps

    private func add(_ name: String, from sender: String, in app: App) throws {
        try app.press(new.enabled(true), timeout: 30)
        try app.wait(.id("rule-editor-save").role("AXButton"), "the editor did not open")
        try app.fill(.id("rule-editor-name").role("AXTextField"), name)
        try app.fill(.id("rule-editor-condition-0-value-0").role("AXTextField"), sender)
        try chooseFolder("Inbox", in: app)
        try save(app)
        try app.wait(switchOf(name), timeout: 30, "\(name) is not listed after Save")
    }

    private func chooseFolder(_ folder: String, in app: App) throws {
        // Below the fold on a tablet's sheet, where a form builds a row only once it is scrolled to.
        let picker = try SettingsCategories.reveal(.id("rule-editor-action-0-folder"), in: app)
        try app.choose(.text(folder), from: picker, "the picker does not offer \(folder)")
        XCTAssertTrue(
            try HarnessApp.wait(until: {
                try app.wait(.id("rule-editor-action-0-folder")).label.contains(folder)
            }),
            "\(folder) was not chosen")
    }

    private func save(_ app: App) throws {
        try app.press(.id("rule-editor-save").role("AXButton").enabled(true), "Save is held")
        try app.waitGone(.id("rule-editor-save"), timeout: 30, "the editor stayed open after Save")
    }

    private func delete(_ name: String, in app: App) throws {
        try press("Delete", on: name, in: app)
        // The question names the rule; its own Delete is the one outside every row.
        try app.wait(.textLike("Delete the rule “\(name)”?"), "Delete did not ask first")
        let inRows = Set(try app.query(.id("rules-row")).flatMap { row in
            try app.query(.button("Delete").under(row)).map(\.h)
        })
        let answer = try app.query(.button("Delete")).first { !inRows.contains($0.h) }
        try app.activate(try XCTUnwrap(answer, "the question has no Delete"))
        try app.waitGone(switchOf(name), timeout: 30, "\(name) is still listed after Delete")
    }

    /// Deletes every rule an earlier run of this class left behind.
    private func deleteLeftovers(_ app: App) throws {
        for _ in 0..<6 {
            guard let left = try app.query(.textLike(prefix).role("AXSwitch")).first else { return }
            try delete(left.label, in: app)
        }
    }

    // MARK: Finding a rule

    private func switchOf(_ name: String) -> Filter {
        .text(name).role("AXSwitch")
    }

    private func row(_ name: String, in app: App) throws -> Element {
        try app.wait(.id("rules-row").has(switchOf(name)), "\(name) has no row")
    }

    private func press(_ button: String, on name: String, in app: App) throws {
        try app.press(.button(button).under(try row(name, in: app)).enabled(true), "\(name) has no \(button)")
    }

    private func top(_ name: String, _ app: App) throws -> CGFloat {
        try app.wait(switchOf(name)).frame?.minY ?? 0
    }
}
