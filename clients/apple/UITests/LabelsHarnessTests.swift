// Labels against the harness (docs/labels.md): alice over JMAP (`stalwart`), whose seeded message
// "Message with flags and a custom keyword" carries the keyword `harness`. Settings → Labels makes,
// renames, recolours and deletes a label and checks a name as it is typed; the row menu's Labels
// submenu and the reading pane's picker put a label on and take it off as the core answers; a
// label pressed in the reading header searches for it. The showcase keeps no labels, so this needs
// the harness (`scripts/dev/harness.sh up`) and skips, saying why, without it.
//
// Each run names its labels afresh and deletes them again, and first deletes any a failed run left.

import XCTest

@MainActor
final class LabelsHarnessTests: XCTestCase {
    private let field = Filter.text("Search mail").role("AXSearchField")
    private let new = Filter.id("labels-new").role("AXButton")
    private let prefix = "UI label"
    private let message = "Message with flags and a custom keyword"

    func testALabelIsMadeRenamedRecolouredAndDeleted() throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try HarnessApp.openSettings("Labels", landed: .id("labels-account"), in: app)
        try app.wait(new.enabled(true), timeout: 30, "the labels were never listed")
        try deleteLeftovers(app)

        let stamp = String(Int(Date().timeIntervalSince1970) % 100_000)
        let name = "\(prefix) A \(stamp)"
        try app.press(new.enabled(true))
        // A name another label has is refused as it is typed, and Create is held.
        try app.fill(.id("labels-name"), "harness")
        try app.wait(.id("labels-name-problem"), "a taken name was not refused")
        XCTAssertFalse(try app.wait(.id("labels-name-confirm")).enabled, "Create is offered for a taken name")
        try app.fill(.id("labels-name"), name)
        try app.waitGone(.id("labels-name-problem"), timeout: 5, "a free name is still refused")
        try app.press(.id("labels-name-confirm").enabled(true), "Create is held for a free name")
        try app.wait(row(name), timeout: 30, "\(name) is not listed after Create")

        let renamed = "\(prefix) B \(stamp)"
        try press("Rename", on: name, in: app)
        try app.fill(.id("labels-name"), renamed)
        try app.press(.id("labels-name-confirm").enabled(true), "Save is held for a new name")
        try app.wait(row(renamed), timeout: 30, "\(renamed) is not listed after Rename")
        XCTAssertFalse(try app.exists(row(name)), "the old name is still listed")

        // A swatch is spoken by its place in the palette, and the chosen one says so.
        try press("Colour", on: renamed, in: app)
        try app.press(.textLike("Colour 3 of").role("AXButton"), "the palette has no third colour")
        try app.settle()
        try press("Colour", on: renamed, in: app)
        XCTAssertTrue(
            try app.wait(.textLike("Colour 3 of").role("AXButton")).selected,
            "the colour chosen is not the one selected")
        try app.press(.button("Cancel"))

        try delete(renamed, in: app)
    }

    /// The row menu's Labels is a submenu (rule 27): the account's labels, each marked as the
    /// message carries it, then New label… and Manage labels…. A label made from New label… is on
    /// the message, and a pick in the submenu takes it off.
    func testTheRowMenusLabelsSubmenuMakesALabelAndTakesItOff() throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try findMessage(app)
        try openSubmenu(app)
        XCTAssertTrue(try app.wait(.button("harness"), timeout: 10, "the submenu has no harness").selected,
                      "the seeded message carries harness")
        try app.wait(.button("Manage labels…"), "the submenu has no Manage labels…")

        let name = "\(prefix) S \(Int(Date().timeIntervalSince1970) % 100_000)"
        try app.press(.button("New label…"), "the submenu has no New label…")
        try app.fill(.id("new-label-name"), name)
        try app.press(.id("new-label-create").enabled(true), "Create is held for a free name")
        try app.waitGone(.id("new-label-name"), timeout: 30, "the sheet stayed after the label was made")
        try openSubmenu(app)
        let made = try app.wait(.button(name), timeout: 10, "the submenu does not list \(name)")
        XCTAssertTrue(made.selected, "the label made is not on the message")
        try app.activate(made)
        try app.settle()
        // Each opening costs a long press, which on an iPad waits out a running animation: three
        // in all, the label putting back being the picker test's.
        try openSubmenu(app)
        let off = try app.wait(.button(name), timeout: 10, "the submenu does not list \(name)")
        XCTAssertFalse(off.selected, "the pick did not take the label off")
        // Closed without a pick: any item pressed would change the seeded message.
        try app.escape(from: off)
        try app.settle()
    }

    /// The picker, from the reading pane's overflow, draws what the core says the message carries
    /// and asks again after each press: a label made in it is on, a press takes it off and another
    /// puts it back. A label kept on the device stays listed with no message carrying it, which a
    /// server keyword alone does not.
    func testThePickerFromTheReadingPaneMakesALabelAndTakesItOffAndOn() throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try findMessage(app)
        try app.tap(app.wait(ShowcaseApp.row(mentioning: message), "the message is not listed"))
        try app.wait(.id("reading-labels"), timeout: 30, "the message did not open")
        try app.press(.button("More actions"), "the reading pane has no More actions")
        try app.press(.id("reading-labels-item"), "the overflow has no Labels…")
        let picker = try app.wait(.id("label-picker"), timeout: 30, "the picker did not open")
        let seeded = Filter.text("harness").role("AXSwitch").under(picker)
        XCTAssertEqual(try app.wait(seeded, timeout: 30, "the picker has no harness").active, true,
                       "the seeded message carries harness")

        let name = "\(prefix) P \(Int(Date().timeIntervalSince1970) % 100_000)"
        try app.fill(.id("label-picker-new-name"), name)
        try app.press(.id("label-picker-create").enabled(true), "Create is held for a free name")
        let made = Filter.text(name).role("AXSwitch").under(picker)
        XCTAssertTrue(try HarnessApp.wait(until: { try app.query(made).first?.active == true }),
                      "the label made is not on the message")
        let spokenOn = spoken(name, in: app)

        try app.press(made)
        XCTAssertTrue(try HarnessApp.wait(until: { try app.query(made).first?.active == false }),
                      "the press did not take the label off")
        // What assistive technology is given, read through XCUITest rather than the agent: on and
        // off are told apart by the row's value or its selected state.
        let spokenOff = spoken(name, in: app)
        XCTAssertNotEqual(spokenOn, spokenOff, "the row reads the same on and off: \(spokenOn)")
        try app.press(made)
        XCTAssertTrue(try HarnessApp.wait(until: { try app.query(made).first?.active == true }),
                      "the second press did not put the label back")
        // Off again, so the seeded message is left as the seed made it.
        try app.press(made)
        XCTAssertTrue(try HarnessApp.wait(until: { try app.query(made).first?.active == false }),
                      "the third press did not take the label off")
        try app.press(.id("label-picker-done"))
    }

    /// A label in the reading header is a full touch target, and pressing it opens the search field
    /// on the query the core runs (docs/search.md rule 15).
    func testAHeaderLabelSearchesForIt() throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try findMessage(app)
        try app.tap(app.wait(ShowcaseApp.row(mentioning: message), "the message is not listed"))
        let chip = try app.wait(.button("harness").under(app.wait(.id("reading-labels"))), timeout: 30,
                                "the header shows no harness label")
        XCTAssertGreaterThanOrEqual(chip.frame?.height ?? 0, 44, "the label is shorter than a fingertip")
        XCTAssertGreaterThanOrEqual(chip.frame?.width ?? 0, 44, "the label is narrower than a fingertip")
        try app.press(.button("harness").under(app.wait(.id("reading-labels"))))
        if !ShowcaseApp.pad, try app.exists(.id("BackButton")) {
            try ShowcaseApp.back(app)
        }
        XCTAssertTrue(
            try HarnessApp.wait(until: {
                try app.query(.role("AXSearchField")).contains { $0.value == "label:keyword:harness" }
            }),
            "the search field does not show the core's query")
    }

    // MARK: Steps

    /// Lists the seeded message by searching for it.
    private func findMessage(_ app: App) throws {
        try ShowcaseApp.showMailbox(app)
        try app.tap(try app.wait(field, "the mailbox bar has no search field"))
        try app.fill(field, "custom keyword", submit: true)
        try app.wait(ShowcaseApp.row(mentioning: message), timeout: 30, "the search found no labelled message")
    }

    /// Opens the seeded message's row menu and its Labels submenu.
    private func openSubmenu(_ app: App) throws {
        try app.longPress(app.wait(ShowcaseApp.row(mentioning: message), "the message is not listed"))
        try app.press(.button("Labels"), "the row menu has no Labels")
    }

    /// The picker row `name` as XCUITest reads it: its value and whether it is selected.
    private func spoken(_ name: String, in app: App) -> String {
        let row = app.input.descendants(matching: .any).matching(identifier: "label-picker-row")
            .matching(NSPredicate(format: "label == %@", name)).firstMatch
        return "value=\(String(describing: row.value)) selected=\(row.isSelected)"
    }

    private func row(_ name: String) -> Filter {
        Filter.id("labels-row").has(.text(name))
    }

    private func delete(_ name: String, in app: App) throws {
        try press("Delete", on: name, in: app)
        try app.wait(.textLike("Delete the label “\(name)”?"), "Delete did not ask first")
        try app.press(.button("Delete label"), "the question has no Delete label")
        try app.waitGone(row(name), timeout: 30, "\(name) is still listed after Delete")
    }

    /// Deletes every label an earlier run of this class left behind.
    private func deleteLeftovers(_ app: App) throws {
        for _ in 0..<6 {
            guard let left = try app.query(.textLike(prefix).role("AXStaticText")).first(where: {
                $0.label.hasPrefix(prefix)
            }) else { return }
            try delete(left.label, in: app)
        }
    }

    /// Presses `item` in the row's menu. The row's swipe and context menu carry the same words, so
    /// the item pressed is the one outside the rows.
    private func press(_ item: String, on name: String, in app: App) throws {
        let menu = try app.wait(.id("labels-row-menu").under(try app.wait(row(name))).enabled(true),
                                "\(name) has no menu")
        try app.activate(menu)
        XCTAssertTrue(
            try HarnessApp.wait(until: {
                let inRows = Set(try app.query(.id("labels-row")).flatMap { row in
                    try app.query(.button(item).under(row)).map(\.h)
                })
                guard let found = try app.query(.button(item).enabled(true)).first(where: {
                    !inRows.contains($0.h)
                }) else { return false }
                try app.activate(found)
                return true
            }),
            "\(name)'s menu has no \(item)")
    }
}
