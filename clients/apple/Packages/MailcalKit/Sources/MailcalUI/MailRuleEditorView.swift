// The rule editor (docs/mail-rules.md rules 12 to 21), drawn from the core's `RuleEditor` while it
// holds one open, as a sheet, as the signature editor is: the rule in a sentence, then its fields.
// Save and Cancel are the record's controls; a save that would delete mail for good asks first, as
// the record's `saveAsks` says. Nothing about the rule is kept here, and every edit is one
// `RuleEditorChange`.

import MailcalBindings
import SwiftUI

struct MailRuleEditorView: View {
    var model: MailboxModel

    @State private var asking: RuleSaveQuestion?

    var body: some View {
        if let editor = model.mailRules.editor {
            sheet(editor)
                .heldQuietly(while: editor.runs, for: SettingsMailRules.heldLookAfter)
                // Cancel is the way out, and is never held: a save it is pressed during runs to its
                // end.
                .interactiveDismissDisabled()
                .mailRulesOutcomes(editor.outcome, passes: false)
                .confirmAlert(
                    $asking,
                    action: L10n.rules_delete_permanently_confirm(),
                    title: { _ in L10n.rules_delete_permanently_confirm_title() },
                    message: { _ in L10n.rules_action_delete_warning() },
                    confirm: { _ in model.rules(.save(confirmed: true)) }
                )
        }
    }

    private func title(_ editor: RuleEditor) -> String {
        editor.isNew ? L10n.rules_editor_new_title() : L10n.rules_editor_edit_title()
    }

    private func form(_ editor: RuleEditor) -> some View {
        Form {
            MailRuleEditorContent(editor: editor, send: model.ruleChange)
        }
        .formStyle(.grouped)
    }

    #if os(macOS)
    /// The Mac's sheet, as the signature editor's: its title, the fields, and Cancel and Save at its
    /// foot, Save the default button.
    private func sheet(_ editor: RuleEditor) -> some View {
        VStack(spacing: 0) {
            Text(title(editor))
                .font(.headline)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 16)
            form(editor)
            Divider()
            HStack {
                Spacer()
                cancel(editor)
                save(editor).buttonStyle(.borderedProminent)
            }
            .padding(16)
        }
        .frame(minWidth: 560, idealWidth: 620, minHeight: 560, idealHeight: 680)
    }
    #else
    /// The phone's and the tablet's sheet: Cancel and Save in its bar, as a sheet that edits does.
    private func sheet(_ editor: RuleEditor) -> some View {
        NavigationStack {
            form(editor)
                .navigationTitle(title(editor))
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { cancel(editor) }
                    ToolbarItem(placement: .confirmationAction) { save(editor) }
                }
        }
    }
    #endif

    private func cancel(_ editor: RuleEditor) -> some View {
        ControlButton(title: L10n.rules_cancel(), control: editor.cancel, shortcut: .cancelAction) {
            model.rules(.cancel)
        }
        .accessibilityIdentifier("rule-editor-cancel")
    }

    /// Sent unconfirmed where the editor asks nothing; where it asks (`saveAsks`), asked first and
    /// sent confirmed once the person answers.
    private func save(_ editor: RuleEditor) -> some View {
        ControlButton(title: L10n.rules_save(), control: editor.save, shortcut: .defaultAction) {
            if let question = editor.saveAsks {
                asking = question
            } else {
                model.rules(.save(confirmed: false))
            }
        }
        .accessibilityIdentifier("rule-editor-save")
    }
}

/// The editor's fields and rows, in the order a person reads them: the rule as a sentence, what the
/// last save came to, the name and the switch where the record carries them, then When, Except when
/// and Then, each under its glyph, and what most people never need under "More options".
struct MailRuleEditorContent: View {
    let editor: RuleEditor
    let send: (RuleEditorChange) -> Void

    private var fields: ControlState { ControlState(enabled: editor.fields.enabled, running: false) }

    var body: some View {
        Section {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(Array(MailRulesWords.summary(editor.preview).enumerated()), id: \.offset) {
                    Text($0.element)
                }
            }
            .font(.callout)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("rule-editor-preview")
            // Said here and never on the page too (docs/mail-rules.md rule 21).
            if let lasting = editor.outcome, !lasting.transient {
                MailRulesOutcomeText(outcome: lasting, id: "rule-editor-outcome")
            }
            if let failure = editor.readFailure {
                MailRuleError(L10n.rules_editor_read_failed())
                MailRuleError(MailRulesWords.failure(failure))
            }
            let whole = editor.problems.filter { RuleEditor.row(of: $0.part) == nil }
            if !whole.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    MailRuleError(L10n.rules_problems_heading())
                    ForEach(Array(whole.enumerated()), id: \.offset) { MailRuleError(MailRulesWords.loss($0.element)) }
                }
                .accessibilityIdentifier("rule-editor-problems")
            }
            if let name = editor.name {
                MailRuleTextField(
                    label: L10n.rules_name(), placeholder: L10n.rules_name_placeholder(), text: name,
                    refusal: editor.nameRefusal, fields: fields, id: "rule-editor-name"
                ) { send(.setName(name: $0)) }
            }
            if let on = editor.enabled {
                ControlToggle(title: L10n.rules_enabled(), note: nil, on: on, control: fields) {
                    send(.setEnabled(enabled: $0))
                }
            }
        }
        conditions
        exceptions
        actions
        if let stop = editor.stop {
            let toggle = ControlToggle(title: L10n.rules_stop(), note: nil, on: stop, control: fields) {
                send(.setStop(stop: $0))
            }
            Section {
                if editor.stopExpert {
                    DisclosureGroup(L10n.rules_more_options()) { toggle }
                } else {
                    toggle
                }
            }
        }
    }

    private var conditions: some View {
        Section {
            if let any = editor.matchAny {
                ControlPicker(
                    title: L10n.rules_part_mode(),
                    labels: [L10n.rules_match_all(), L10n.rules_match_any()],
                    selected: any ? 1 : 0, control: fields
                ) { send(.setMatchAny(matchAny: $0 == 1)) }
            }
            if editor.conditions.isEmpty {
                MailRulesNote(L10n.rules_no_conditions(), id: "rule-editor-no-conditions")
            }
            conditionRows(.conditions, editor.conditions, kinds: editor.conditionKinds)
            if let add = editor.addCondition {
                addButton(L10n.rules_add_condition(), add, id: "rule-editor-add-condition") {
                    send(.addCondition(list: .conditions))
                }
            }
        } header: {
            MailRuleSectionHeading(L10n.rules_conditions_heading(), systemImage: "envelope")
        }
    }

    /// Except when: an empty list is its Add button alone; the heading comes once it holds one.
    @ViewBuilder
    private var exceptions: some View {
        if let rows = editor.exceptions {
            Section {
                conditionRows(.exceptions, rows, kinds: editor.exceptionKinds)
                if let add = editor.addException {
                    addButton(L10n.rules_add_exception(), add, id: "rule-editor-add-exception") {
                        send(.addCondition(list: .exceptions))
                    }
                }
            } header: {
                if !rows.isEmpty {
                    MailRuleSectionHeading(L10n.rules_exceptions_heading(), systemImage: "nosign")
                }
            }
        }
    }

    private var actions: some View {
        Section {
            ForEach(Array(editor.actions.enumerated()), id: \.offset) { index, row in
                // The label picker is not drawn here yet: Apply label is offered to no row, and a
                // row that already is one keeps its kind in its menu.
                let menu = MailRuleKindMenu(
                    editor.actionKinds.filter { $0 != .applyLabel || row.kind == .applyLabel },
                    expert: editor.expertActionKinds)
                MailRuleActionRowView(
                    index: UInt32(index), row: row, menu: menu, folders: editor.folders,
                    problems: editor.problems.filter { $0.part == .action(index: UInt32(index)) },
                    fields: fields, send: send)
            }
            if editor.noAction { MailRuleError(L10n.rules_no_action()) }
            if let add = editor.addAction {
                addButton(L10n.rules_add_action(), add, id: "rule-editor-add-action") { send(.addAction) }
            }
        } header: {
            MailRuleSectionHeading(L10n.rules_actions_heading(), systemImage: "arrow.forward")
        }
    }

    private func conditionRows(
        _ list: RuleConditionList, _ rows: [RuleConditionRow], kinds: [RuleConditionKind]
    ) -> some View {
        let menu = MailRuleKindMenu(kinds, expert: editor.expertConditionKinds)
        return ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
            let at = UInt32(index)
            let part: RulePart = list == .conditions ? .condition(index: at) : .exception(index: at)
            MailRuleConditionRowView(
                list: list, index: at, row: row, menu: menu,
                problems: editor.problems.filter { $0.part == part }, fields: fields, send: send)
        }
    }

    private func addButton(
        _ title: String, _ control: ControlState, id: String, action: @escaping () -> Void
    ) -> some View {
        ControlButton(
            title: title, systemImage: "plus",
            control: ControlState(enabled: control.enabled, running: false), action: action
        )
        .buttonStyle(.borderless)
        .accessibilityIdentifier(id)
    }
}

/// A section's heading under its glyph.
struct MailRuleSectionHeading: View {
    let text: String
    let systemImage: String

    init(_ text: String, systemImage: String) {
        self.text = text
        self.systemImage = systemImage
    }

    var body: some View {
        Label(text, systemImage: systemImage)
            .font(.headline)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A line saying what is wrong, beside what it is about.
struct MailRuleError: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.red)
            .fixedSize(horizontal: false, vertical: true)
    }
}
