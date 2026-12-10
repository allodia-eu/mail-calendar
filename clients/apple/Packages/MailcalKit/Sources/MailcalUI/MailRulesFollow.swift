// What Settings → Rules keeps between two reads of the core's records, none of it a copy of a rule:
// a field's text as typed while the record catches up, where focus goes back once the editor
// closes, which outcomes were said, and how a kind picker lists its kinds. Plain values, so the
// unit suite can pin them without a screen.

import MailcalBindings

/// One editor field's text as typed, following the record.
///
/// A keystroke is sent at once, but a record read before the core had it can still be drawn: one
/// holding a text the field sent on its way to what it holds now. So the field remembers the texts
/// it sent and has not seen come back, and a record holding one of them is the core catching up,
/// never a reason to move the field. Only a record that moved to a text the field never sent (a
/// row's kind changed, another rule found) is drawn over what is typed.
struct MailRuleFieldText {
    private(set) var text: String
    private var drawn: String
    private var sent: [String] = []

    init(_ initial: String) {
        text = initial
        drawn = initial
    }

    /// Follows the record's `record`.
    mutating func follow(_ record: String) {
        guard record != drawn else { return }
        drawn = record
        if let seen = sent.firstIndex(of: record) {
            // Everything sent before it has been overtaken; what came after is still on its way.
            sent.removeFirst(seen + 1)
            return
        }
        sent.removeAll()
        text = record
    }

    /// The person typed `next`; whether it differs from what the field held, and so is sent.
    mutating func type(_ next: String) -> Bool {
        guard next != text else { return false }
        text = next
        sent.append(next)
        return true
    }
}

/// Which field "Add value" or "Add address" made, so focus goes to it: the press says how many
/// fields stood, and the record holding more is the one that brought the new field.
struct MailRuleNewField {
    private var awaiting: Int?

    /// "Add" was pressed while `count` fields stood.
    mutating func added(_ count: Int) {
        awaiting = count
    }

    /// The record now holds `count` fields: whether the last of them is the one to focus.
    mutating func arrived(_ count: Int) -> Bool {
        guard let before = awaiting, count > before else { return false }
        awaiting = nil
        return true
    }
}

/// What takes focus on the page.
enum MailRulesFocus: Hashable {
    /// A row's Edit, by the row's `key`, which survives the read that follows a save.
    case row(String)
    case newRule
}

/// Where focus goes back to when the editor closes: the row the page names (`focusAfterEditor`)
/// where it is listed and can be edited, else New rule. Decided once the page says it is settled
/// (`focusPending` clear): the editor can close before the rules it saved are listed.
struct MailRulesFocusReturn {
    private var open = false
    private var deciding = false

    /// The page came on screen, an editor open or not: one already open, as when the page is shown
    /// again while the core still holds it, gives focus back when it closes.
    mutating func appeared(editorOpen: Bool) {
        open = editorOpen
    }

    /// Follows whether the editor is open; once it has closed and the page is not `pending`, what
    /// takes focus.
    mutating func follow(
        editorOpen: Bool, pending: Bool, target: String?, rows: [RuleRow]
    ) -> MailRulesFocus? {
        if open && !editorOpen { deciding = true }
        open = editorOpen
        guard deciding, !editorOpen, !pending else { return nil }
        deciding = false
        guard let target, rows.contains(where: { $0.key == target && $0.edit != nil }) else {
            return .newRule
        }
        return .row(target)
    }
}

/// Which outcomes were acted on, by serial: one standing when the page opened was said before.
struct MailRulesSerials {
    private var seen: UInt64

    init(opened: UInt64?) {
        seen = opened ?? 0
    }

    /// Whether `serial` is newer than any acted on, marking it acted on.
    mutating func fresh(_ serial: UInt64?) -> Bool {
        guard let serial, serial > seen else { return false }
        seen = serial
        return true
    }
}

/// A kind picker's list: the common kinds first, then those under "More options".
struct MailRuleKindMenu<Kind: Equatable> {
    let common: [Kind]
    let more: [Kind]

    /// `kinds` in the record's order, the ones in `expert` after "More options".
    init(_ kinds: [Kind], expert: [Kind]) {
        common = kinds.filter { !expert.contains($0) }
        more = kinds.filter { expert.contains($0) }
    }
}

extension RulesPage {
    /// Work runs on the page: a control on it running. Only then may a control that becomes held
    /// keep its look (docs/waiting.md rule 8).
    var runs: Bool {
        var controls = [picker, refresh] + [add].compactMap { $0 }
        for row in rules {
            controls += [row.toggle, row.edit, row.moveUp, row.moveDown, row.delete].compactMap { $0 }
        }
        return controls.contains { $0.running }
    }
}

extension RuleEditor {
    /// Work runs in the editor: its save, or a Cancel waiting for the save to end.
    var runs: Bool { save.running || cancel.running }

    /// The row a problem is said beside, or `nil` for a part of the whole rule, said above the rows.
    static func row(of part: RulePart) -> UInt32? {
        switch part {
        case let .condition(index), let .exception(index), let .action(index): index
        case .rule, .mode, .stop, .enabled, .name, .order: nil
        }
    }
}

extension RuleActionRow {
    /// What the folder picker shows while no folder it offers is chosen, in the record's order: the
    /// folder the account has but the picker does not offer, the role it files into by, the path
    /// the rule names, a folder the account no longer has; otherwise the invitation to choose one.
    var folderPlaceholder: String {
        folderName
            ?? folderRole.flatMap(MailRulesWords.role)
            ?? folderPath
            ?? (folderGone ? L10n.rules_summary_unknown_folder() : L10n.rules_choose_folder())
    }
}
