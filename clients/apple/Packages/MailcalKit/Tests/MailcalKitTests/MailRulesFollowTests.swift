// What Settings → Rules keeps between two reads of the core's records (docs/mail-rules.md rules 5,
// 11 and 12, docs/waiting.md rule 8): a field's text while the record catches up, where focus goes
// once the editor closes, which outcome is new, how a kind picker lists its kinds, when a held
// control looks held, and when the page runs work.

import MailcalBindings
import Testing

@testable import MailcalUI

private let free = ControlState(enabled: true, running: false)

private func rule(_ key: String, editable: Bool = true) -> RuleRow {
    RuleRow(
        id: "id-\(key)", key: key, name: nil, summary: nil, enabled: true, inError: false,
        madeElsewhere: !editable, readOnly: false, toggle: free, edit: editable ? free : nil,
        moveUp: free, moveDown: free, delete: free)
}

@Suite struct MailRulesFollowTests {
    @Test func aFieldKeepsWhatWasTypedWhileTheRecordCatchesUp() {
        var field = MailRuleFieldText("")
        let answer1 = field.type("a")
        #expect(answer1)
        let answer2 = field.type("ab")
        #expect(answer2)
        // A record read between the two keystrokes holds the first: the core catching up.
        field.follow("a")
        #expect(field.text == "ab")
        field.follow("ab")
        #expect(field.text == "ab")
        let answer3 = field.type("ab")
        #expect(!answer3, "the same text is not sent twice")
    }

    @Test func aFieldFollowsTheRecordWhenItMovedToSomethingNeverSent() {
        var field = MailRuleFieldText("old")
        _ = field.type("olde")
        field.follow("new")
        #expect(field.text == "new")
        // Nothing it sent before is still on its way.
        field.follow("olde")
        #expect(field.text == "olde")
    }

    @Test func aNewFieldIsFocusedOnceTheRecordHoldsItAndOnlyThen() {
        var added = MailRuleNewField()
        let answer4 = added.arrived(2)
        #expect(!answer4, "nothing was added")
        added.added(1)
        let answer5 = added.arrived(1)
        #expect(!answer5, "the record has not caught up")
        let answer6 = added.arrived(2)
        #expect(answer6)
        let answer7 = added.arrived(3)
        #expect(!answer7, "it answers once")
    }

    @Test func focusReturnsToTheRuleTheEditorSavedThoughItsIdChanged() {
        var focus = MailRulesFocusReturn()
        let answer8 = focus.follow(editorOpen: true, pending: false, target: nil, rows: [])
        #expect(answer8 == nil)
        let rows = [rule("a"), rule("b")]
        let answer9 = focus.follow(editorOpen: false, pending: false, target: "b", rows: rows)
        #expect(answer9 == .row("b"))
        let answer10 = focus.follow(editorOpen: false, pending: false, target: "b", rows: rows)
        #expect(answer10 == nil, "it answers once")
    }

    @Test func focusWaitsForTheRulesTheEditorSavedToBeListed() {
        var focus = MailRulesFocusReturn()
        _ = focus.follow(editorOpen: true, pending: false, target: nil, rows: [])
        let closed = focus.follow(editorOpen: false, pending: true, target: nil, rows: [rule("a")])
        #expect(closed == nil, "neither a row nor New rule while the save's work runs")
        let again = focus.follow(editorOpen: false, pending: true, target: nil, rows: [rule("a")])
        #expect(again == nil)
        let settled = focus.follow(editorOpen: false, pending: false, target: "b", rows: [rule("a"), rule("b")])
        #expect(settled == .row("b"))
        let once = focus.follow(editorOpen: false, pending: false, target: "b", rows: [rule("a"), rule("b")])
        #expect(once == nil, "it answers once")
    }

    @Test func focusReturnsToNewRuleWhenThePageNamesNoRowItCanFocus() {
        var focus = MailRulesFocusReturn()
        _ = focus.follow(editorOpen: true, pending: false, target: nil, rows: [])
        let answer11 = focus.follow(editorOpen: false, pending: false, target: nil, rows: [rule("a")])
        #expect(answer11 == .newRule)
        _ = focus.follow(editorOpen: true, pending: false, target: nil, rows: [])
        let answer12 = focus.follow(editorOpen: false, pending: false, target: "gone", rows: [rule("a")])
        #expect(answer12 == .newRule)
        _ = focus.follow(editorOpen: true, pending: false, target: nil, rows: [])
        let answer13 = focus.follow(editorOpen: false, pending: false, target: "x", rows: [rule("x", editable: false)])
        #expect(answer13 == .newRule)
    }

    @Test func eachNewOutcomeIsSaidOnceAndTheOneStandingAtOpeningIsNot() {
        var serials = MailRulesSerials(opened: 4)
        let answer14 = serials.fresh(4)
        #expect(!answer14)
        let answer15 = serials.fresh(5)
        #expect(answer15)
        let answer16 = serials.fresh(5)
        #expect(!answer16)
        let answer17 = serials.fresh(nil)
        #expect(!answer17)
        var first = MailRulesSerials(opened: nil)
        let answer18 = first.fresh(1)
        #expect(answer18)
    }

    @Test func expertKindsComeAfterMoreOptionsInTheRecordsOrder() {
        let menu = MailRuleKindMenu(
            [RuleActionKind.moveToFolder, .redirect, .markRead, .forward], expert: [.redirect])
        #expect(menu.common == [.moveToFolder, .markRead, .forward])
        #expect(menu.more == [.redirect])
    }

    @Test func aControlThatAppearsHeldIsDrawnHeldAtOnce() {
        let held = ControlState(enabled: false, running: false)
        // The first row's Move up, a new rule's Save: held from their first draw.
        let look = HeldLook().advanced(to: .init(enabled: false, quiet: false))
        #expect(!look.looksEnabled(held, quiet: false))
        // Still held once work starts on the page.
        #expect(!look.looksEnabled(held, quiet: true))
        // Drawn for the first time while work runs.
        #expect(!HeldLook().looksEnabled(held, quiet: true))
    }

    @Test func aControlThatBecomesHeldWhileWorkRunsIsQuietThenHeld() {
        let held = ControlState(enabled: false, running: false)
        var look = HeldLook().advanced(to: .init(enabled: true, quiet: false))
        // Work starts: the same draw holds the control and makes the page quiet.
        #expect(look.looksEnabled(held, quiet: true))
        look = look.advanced(to: .init(enabled: false, quiet: true))
        #expect(look.looksEnabled(held, quiet: true))
        // The quiet window ends while the work still runs.
        look = look.advanced(to: .init(enabled: false, quiet: false))
        #expect(!look.looksEnabled(held, quiet: false))
    }

    @Test func aControlHeldWithNoWorkRunningIsDrawnHeld() {
        let held = ControlState(enabled: false, running: false)
        let look = HeldLook().advanced(to: .init(enabled: true, quiet: false))
        #expect(!look.looksEnabled(held, quiet: false))
    }

    @Test func aRunningControlLooksUsableOnlyOnAPageThatOptsIn() {
        let running = ControlState(enabled: false, running: true)
        #expect(HeldLook().looksEnabled(running, quiet: false))
        #expect(HeldLook().looksEnabled(free, quiet: true))
        // Every other page draws a control as its `enabled` says, its spinner beside it.
        #expect(!HeldLook().looksEnabled(running, quiet: nil))
        #expect(HeldLook().looksEnabled(free, quiet: nil))
    }

    @Test func thePageRunsWhileAControlOnItRuns() {
        let held = ControlState(enabled: false, running: false)
        let running = ControlState(enabled: false, running: true)
        func page(refresh: ControlState, rows: [RuleRow]) -> RulesPage {
            RulesPage(
                accounts: [], selected: "a", picker: held, state: .listed, rules: rows,
                inactive: false, add: held, refresh: refresh, remedy: nil, outcome: nil,
                editorOpen: false, focusAfterEditor: nil, focusPending: false)
        }
        // The editor open holds everything and runs nothing.
        #expect(!page(refresh: held, rows: [rule("a")]).runs)
        #expect(page(refresh: running, rows: []).runs)
        var switching = rule("b")
        switching.toggle = running
        #expect(page(refresh: held, rows: [rule("a"), switching]).runs)
    }

    @Test func anEditorOpenWhenThePageAppearsGivesFocusBackWhenItCloses() {
        var focus = MailRulesFocusReturn()
        focus.appeared(editorOpen: true)
        let answer = focus.follow(editorOpen: false, pending: false, target: "a", rows: [rule("a")])
        #expect(answer == .row("a"))
    }

    @Test func aFolderPickerSaysWhatStandsInForAFolderItDoesNotOffer() {
        func row(name: String? = nil, role: FolderRole? = nil, path: String? = nil, gone: Bool = false) -> RuleActionRow {
            RuleActionRow(
                kind: .moveToFolder, takesFolder: true, folder: nil, folderName: name, needsFolder: false,
                folderPath: path, folderRole: role, folderGone: gone, takesLabels: false, labels: [], needsLabel: false,
                canAddLabel: false, canRemoveLabel: false, addresses: [], canAddAddress: false,
                canRemoveAddress: false, destructive: false)
        }
        #expect(row(name: "All Mail", role: .archive).folderPlaceholder == "All Mail")
        #expect(row(role: .archive, path: "x").folderPlaceholder == L10n.folder_archive())
        #expect(row(path: "Old/Stuff").folderPlaceholder == "Old/Stuff")
        #expect(row(gone: true).folderPlaceholder == L10n.rules_summary_unknown_folder())
        #expect(row().folderPlaceholder == L10n.rules_choose_folder())
    }

    @Test func aProblemIsSaidBesideItsRowOrAboveTheRows() {
        #expect(RuleEditor.row(of: .condition(index: 2)) == 2)
        #expect(RuleEditor.row(of: .action(index: 0)) == 0)
        #expect(RuleEditor.row(of: .mode) == nil)
        #expect(RuleEditor.row(of: .rule) == nil)
    }
}
