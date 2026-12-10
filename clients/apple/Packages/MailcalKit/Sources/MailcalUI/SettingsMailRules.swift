// Settings → Rules (docs/mail-rules.md), drawn from the core's `RulesPage`: the account picker, the
// selected account's state or its rules with exactly the controls each row offers, New rule, and
// what the last change came to. Every control is the record's, drawn through the control
// components (docs/waiting.md), and sends a `RulesIntent`; a control the record leaves out is not
// drawn. While the core holds an editor open it is a sheet over the page (MailRuleEditorView).

import MailcalBindings
import SwiftUI

struct SettingsMailRules: View {
    var model: MailboxModel

    @State private var deleting: RuleRow?
    @State private var focusReturn = MailRulesFocusReturn()
    @FocusState private var focus: MailRulesFocus?
    @AccessibilityFocusState private var spoken: MailRulesFocus?
    @Environment(\.settingsScroll) private var scroll

    private var page: RulesPage? { model.mailRules.page }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let page { content(page) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        // Quick work draws nothing disabled on this page (docs/waiting.md rule 8).
        .heldQuietly(while: page?.runs ?? false, for: Self.heldLookAfter)
        .onAppear {
            focusReturn.appeared(editorOpen: model.mailRules.editor != nil)
            model.rulesPageOpened()
        }
        .onDisappear(perform: leave)
        .mailRulesOutcomes(page?.outcome)
        .sheet(isPresented: editorShown) {
            MailRuleEditorView(model: model)
        }
        .confirmAlert(
            $deleting,
            action: L10n.rules_delete_confirm(),
            title: { rule in
                rule.name.flatMap { $0.isEmpty ? nil : L10n.rules_delete_title_named(name: $0) }
                    ?? L10n.rules_delete_title()
            },
            message: { _ in L10n.rules_delete_message() },
            confirm: { model.rules(.delete(rule: $0.id)) }
        )
        .onChange(of: model.mailRules.editor != nil) { _, open in returnFocus(editorOpen: open) }
        .onChange(of: model.mailRules.page?.focusPending ?? false) { _, _ in
            returnFocus(editorOpen: model.mailRules.editor != nil)
        }
    }

    static var heldLookAfter: Duration { .milliseconds(Int(heldLookAfterMs())) }

    /// The page was left or Settings closed: an editor still open is cancelled, so none is left
    /// to land in later (docs/mail-rules.md rule 11), and nothing is asked until the page opens again.
    private func leave() {
        if model.mailRules.editor != nil { model.rules(.cancel) }
        model.rulesPageClosed()
    }

    /// The editor sheet, shown while the core holds an editor open. It is never swiped away
    /// (`interactiveDismissDisabled`), so its Cancel is the way out.
    private var editorShown: Binding<Bool> {
        Binding(
            get: { model.mailRules.editor != nil },
            set: { if !$0, model.mailRules.editor != nil { model.rules(.cancel) } }
        )
    }

    @ViewBuilder
    private func content(_ page: RulesPage) -> some View {
        if page.state == .noAccounts {
            MailRulesNote(L10n.rules_no_accounts(), id: "rules-no-accounts")
        } else {
            HStack(alignment: .bottom, spacing: 12) {
                ControlPicker(
                    title: L10n.rules_account(),
                    labels: page.accounts.map(MailRulesWords.account),
                    selected: page.accounts.firstIndex { $0.accountId == page.selected } ?? -1,
                    control: page.picker
                ) { index in
                    if page.accounts.indices.contains(index) {
                        model.rules(.selectAccount(account: page.accounts[index].accountId))
                    }
                }
                .accessibilityIdentifier("rules-account")
                Spacer(minLength: 0)
                // Beside the account it reads again, once its rules are listed.
                if page.state == .listed {
                    ControlButton(title: L10n.rules_refresh(), control: page.refresh) {
                        model.rules(.refresh)
                    }
                    .buttonStyle(.bordered)
                }
            }
            if let lasting = page.outcome, !lasting.transient {
                MailRulesOutcomeText(outcome: lasting, id: "rules-outcome")
            }
            state(page)
        }
    }

    @ViewBuilder
    private func state(_ page: RulesPage) -> some View {
        switch page.state {
        case .noAccounts: EmptyView()
        case .loading:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(L10n.rules_loading()).font(.callout)
            }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("rules-loading")
        case .notConnected: MailRulesNote(L10n.rules_not_connected(), id: "rules-not-connected")
        case .notOffered: MailRulesNote(L10n.rules_not_offered(), id: "rules-not-offered")
        case let .failed(failure):
            SettingsGroup(heading: L10n.rules_read_failed(), description: MailRulesWords.failure(failure)) {
                failedControls(page)
            }
        case .listed: list(page)
        }
    }

    /// Try again, and the remedy the page offers beside it where Try again cannot help.
    @ViewBuilder
    private func failedControls(_ page: RulesPage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if page.remedy == .signInAgain, let account = page.selected {
                MailRulesNote(L10n.rules_sign_in_again_hint(), id: "rules-sign-in-again-hint")
                // Opens the browser and starts nothing on this page: held with it, never running.
                ControlButton(
                    title: L10n.rules_sign_in_again(),
                    control: ControlState(enabled: page.refresh.enabled, running: false)
                ) { model.signInThroughBrowser(account) }
                .buttonStyle(.borderedProminent)
            }
            ControlButton(title: L10n.rules_try_again(), control: page.refresh) {
                model.rules(.refresh)
            }
            .buttonStyle(.bordered)
        }
    }

    /// The selected account's rules, in the server's order, with New rule beneath them.
    @ViewBuilder
    private func list(_ page: RulesPage) -> some View {
        if page.inactive {
            MailRulesNote(L10n.rules_inactive(), id: "rules-inactive")
        }
        if page.rules.isEmpty {
            GroupBox {
                MailRulesNote(L10n.rules_empty(), id: "rules-empty")
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(Card.inset)
            }
        } else {
            SettingsList(page.rules, id: \.key) { row($0) }
        }
        if let add = page.add {
            ControlButton(title: L10n.rules_new(), systemImage: "plus", control: add) {
                model.rules(.new)
            }
            .buttonStyle(.bordered)
            .focused($focus, equals: .newRule)
            .accessibilityFocused($spoken, equals: .newRule)
            .accessibilityIdentifier("rules-new")
            .id(MailRulesFocus.newRule)
        }
    }

    /// One rule as a list row: what it is and does, which opens the editor where the rule offers
    /// Edit; then its switch, and a menu with every control it offers, which a secondary click or
    /// a long press raises too. While work the row started runs, its spinner takes the menu's
    /// place: the row is held meanwhile (docs/mail-rules.md rule 11), and nothing beside it moves.
    private func row(_ rule: RuleRow) -> some View {
        let title = MailRulesWords.title(name: rule.name, summary: rule.summary)
        let works = [rule.toggle, rule.moveUp, rule.moveDown, rule.delete].contains { $0?.running == true }
        return HStack(spacing: 10) {
            description(rule, title: title)
            if let toggle = rule.toggle {
                ControlRowSwitch(title: title, on: rule.enabled, control: toggle) { _ in
                    model.rules(.toggle(rule: rule.id))
                }
            }
            ZStack {
                if works {
                    ProgressView().controlSize(.small)
                } else {
                    actions(rule)
                }
            }
            #if os(iOS)
            // A 44-point target whose glyph ends where the row's text does on the other side.
            .frame(width: 44)
            .padding(.trailing, -11)
            #else
            .frame(width: 20)
            #endif
        }
        .padding(.vertical, 6)
        .contextMenu { actionItems(rule) }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("rules-row")
        .id(MailRulesFocus.row(rule.key))
    }

    /// The rule's title, "Off" beside it while it is switched off, what it does and what the server
    /// says of it.
    @ViewBuilder
    private func description(_ rule: RuleRow, title: String) -> some View {
        let text = VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(title)
                if !rule.enabled {
                    Text(L10n.rules_off()).font(.caption).foregroundStyle(.secondary)
                }
            }
            if let summary = rule.summary {
                ForEach(Array(MailRulesWords.summary(summary).enumerated()), id: \.offset) {
                    Text($0.element).font(.subheadline).foregroundStyle(.secondary)
                }
            }
            if rule.madeElsewhere { MailRulesNote(L10n.rules_made_elsewhere(), id: nil) }
            if rule.inError {
                Label(L10n.rules_in_error(), systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(.red)
            }
            if rule.readOnly { MailRulesNote(L10n.rules_read_only(), id: nil) }
        }
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading)
        .contentShape(Rectangle())
        if let edit = rule.edit {
            Button { if edit.enabled { model.rules(.edit(rule: rule.id)) } } label: { text }
                .buttonStyle(.plain)
                .heldLook(edit)
                .help(L10n.rules_edit())
                .accessibilityHint(L10n.rules_edit())
                .focused($focus, equals: .row(rule.key))
                .accessibilityFocused($spoken, equals: .row(rule.key))
        } else {
            text.accessibilityElement(children: .combine)
        }
    }

    /// The row's menu, held while nothing in it can be used.
    @ViewBuilder
    private func actions(_ rule: RuleRow) -> some View {
        let offered = [rule.edit, rule.moveUp, rule.moveDown, rule.delete].compactMap { $0 }
        if !offered.isEmpty {
            ControlMenu(control: ControlState(enabled: offered.contains(where: \.enabled), running: false)) {
                actionItems(rule)
            } label: {
                Label(L10n.a11y_more_actions(), systemImage: "ellipsis.circle")
                    .labelStyle(.iconOnly)
                    #if os(iOS)
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(Rectangle())
                    #endif
            }
            .menuStyle(.button)
            .buttonStyle(.borderless)
            .menuIndicator(.hidden)
            .fixedSize()
            .help(L10n.a11y_more_actions())
            .accessibilityIdentifier("rules-row-actions")
        }
    }

    /// Every control the record offers on the rule, each only where it is offered.
    @ViewBuilder
    private func actionItems(_ rule: RuleRow) -> some View {
        if let edit = rule.edit {
            ControlButton(title: L10n.rules_edit(), systemImage: "pencil", control: edit) {
                model.rules(.edit(rule: rule.id))
            }
        }
        if let up = rule.moveUp {
            ControlButton(title: L10n.rules_move_up(), systemImage: "arrow.up", control: up) {
                model.rules(.moveUp(rule: rule.id))
            }
        }
        if let down = rule.moveDown {
            ControlButton(title: L10n.rules_move_down(), systemImage: "arrow.down", control: down) {
                model.rules(.moveDown(rule: rule.id))
            }
        }
        if let delete = rule.delete {
            Divider()
            ControlButton(title: L10n.rules_delete(), systemImage: "trash", role: .destructive, control: delete) {
                deleting = rule
            }
        }
    }

    /// Once the editor has closed: focus, and the scroll, to the row the page names, else New rule.
    private func returnFocus(editorOpen: Bool) {
        guard let page,
              let target = focusReturn.follow(
                  editorOpen: editorOpen, pending: page.focusPending,
                  target: page.focusAfterEditor, rows: page.rules)
        else { return }
        Task { @MainActor in
            // After the sheet has gone and the listing that follows the save is laid out.
            try? await Task.sleep(for: .milliseconds(350))
            withAnimation { scroll?.scrollTo(target, anchor: .center) }
            focus = target
            spoken = target
        }
    }
}

/// An icon button in a rule's row, named for assistive technology by its title, and as large a
/// target as the platform asks for.
struct MailRuleIconButton: View {
    let title: String
    let systemImage: String
    var role: ButtonRole?
    let control: ControlState
    let action: () -> Void

    var body: some View {
        ControlButton(title: title, systemImage: systemImage, role: role, control: control, action: action)
            .labelStyle(MailRuleIconLabel())
            .buttonStyle(.borderless)
            .help(title)
            // The label style draws the glyph alone, which leaves the button its title to be read by.
            .accessibilityLabel(title)
    }
}

/// The glyph alone, in a 44-point target on a touch screen (HIG, "Buttons").
private struct MailRuleIconLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.icon
            #if os(iOS)
            .frame(minWidth: 44, minHeight: 44)
            #else
            .frame(minWidth: 24, minHeight: 24)
            #endif
            .contentShape(Rectangle())
    }
}

/// A plain line of explanation under or between controls.
struct MailRulesNote: View {
    let text: String
    let id: String?

    init(_ text: String, id: String?) {
        self.text = text
        self.id = id
    }

    var body: some View {
        Text(text)
            .font(.callout)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityIdentifier(id ?? "")
    }
}
