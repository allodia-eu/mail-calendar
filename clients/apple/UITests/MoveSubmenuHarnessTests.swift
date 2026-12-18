// The row menu's Move submenu against the harness (docs/row-actions.md rule 11, docs/folder-pane.md
// rule 24): alice over JMAP (`stalwart`), whose seeded "Kickoff notes" sits in
// Projects/Clients/Acme beside a sibling Projects/Internal. A folder holding others opens them,
// itself first; a folder mail was moved to heads the submenu after the move. The message goes back
// to Acme before the test ends, so the seed is as it was; a run that fails between the two moves
// leaves it in Internal, which `scripts/dev/harness.sh reseed` puts right. Needs the harness and
// skips, saying why, without it.

import XCTest

@MainActor
final class MoveSubmenuHarnessTests: XCTestCase {
    private let field = Filter.text("Search mail").role("AXSearchField")
    private let message = "Kickoff notes"

    func testTheRowMenusMoveSubmenuFilesMailInANestedFolderAndListsItAsRecent() throws {
        let app = try HarnessApp.launch("stalwart", ports: [28080])
        try ShowcaseApp.showMailbox(app)
        try app.tap(try app.wait(field, "the mailbox bar has no search field"))
        try app.fill(field, message, submit: true)

        try openMove(app)
        try app.press(.button("Projects"), "the Move submenu has no Projects")
        try app.press(.button("Internal"), "Projects opens no Internal")
        try app.settle()

        // Internal now heads the submenu, and takes nothing more: the message is there.
        XCTAssertTrue(
            try HarnessApp.wait(until: {
                try openMove(app)
                let recent = try app.wait(.button("Internal"), timeout: 10, "no recent Internal")
                let landed = !recent.enabled
                if !landed { try app.escape(from: recent) }
                return landed
            }),
            "the message never reached Internal")

        try app.press(.button("Projects"), "the Move submenu has no Projects")
        try app.press(.button("Clients"), "Projects opens no Clients")
        try app.press(.button("Acme"), "Clients opens no Acme")
        try app.settle()
    }

    /// Opens the message's row menu and its Move submenu.
    private func openMove(_ app: App) throws {
        try app.longPress(app.wait(ShowcaseApp.row(mentioning: message), timeout: 30, "the message is not listed"))
        try app.press(.button("Move"), "the row menu has no Move")
    }
}
