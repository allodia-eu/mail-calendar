// The label pickers of a rule's Apply label row (docs/mail-rules.md rules 25 and 26): one picker
// for each label the row holds, Add label and a remove button per label where the record offers
// them, and the line saying a picker has no label yet. Every pick is one of the editor's `labels`.

import MailcalBindings
import SwiftUI

struct MailRuleLabelPickers: View {
    let index: UInt32
    let row: RuleActionRow
    /// The editor's `labels`: what each picker offers, in the labels page's order.
    let offered: [RuleLabel]
    let fields: ControlState
    let id: String
    let send: (RuleEditorChange) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(row.labels.enumerated()), id: \.offset) { position, label in
                HStack(alignment: .firstTextBaseline) {
                    picker(at: UInt32(position), label)
                    if row.canRemoveLabel {
                        MailRuleIconButton(
                            title: L10n.rules_remove_label(number: MailRulesWords.counted(UInt32(position))),
                            systemImage: "minus.circle", control: fields
                        ) { send(.removeLabel(row: index, label: UInt32(position))) }
                        .accessibilityIdentifier("\(id)-remove-label-\(position)")
                    }
                }
            }
            if row.canAddLabel {
                ControlButton(title: L10n.rules_add_label(), systemImage: "plus", control: fields) {
                    send(.addLabel(row: index))
                }
                .buttonStyle(.borderless)
                .accessibilityIdentifier("\(id)-add-label")
            }
            if row.needsLabel { MailRuleError(L10n.rules_needs_label()) }
        }
    }

    /// The editor's labels, each by its whole name; closed, the label chosen, else what the record
    /// says in its place. A label another picker of the row holds is listed and not a pick, since
    /// the core changes nothing for it.
    private func picker(at position: UInt32, _ label: RuleLabel) -> some View {
        let chosen = Self.chosenIndex(label, in: offered)
        let held = Self.heldElsewhere(row.labels, besides: Int(position))
        return Picker(
            selection: Binding(
                get: { chosen },
                set: { choice in
                    if choice != chosen, offered.indices.contains(choice), fields.enabled {
                        send(.setLabel(row: index, label: position, id: offered[choice].id))
                    }
                })
        ) {
            if chosen < 0 {
                Text(MailRulesWords.labelChoice(label)).tag(-1).selectionDisabled()
            }
            ForEach(offered.indices, id: \.self) { choice in
                Text(offered[choice].name)
                    .tag(choice)
                    .selectionDisabled(held.contains(offered[choice].id))
            }
        } label: {
            Text(L10n.rules_choose_label())
        } currentValueLabel: {
            Text(MailRulesWords.labelChoice(label))
        }
        .pickerStyle(.menu)
        .labelsHidden()
        .fixedSize()
        .heldLook(fields)
        .accessibilityIdentifier("\(id)-label-\(position)")
    }

    /// Where `label` is among the offered labels, or -1 for none chosen or one the account no
    /// longer lists, which the picker shows by its name.
    nonisolated static func chosenIndex(_ label: RuleLabel, in offered: [RuleLabel]) -> Int {
        guard label.chosen else { return -1 }
        return offered.firstIndex { $0.id == label.id } ?? -1
    }

    /// The ids the row's other pickers hold.
    nonisolated static func heldElsewhere(_ labels: [RuleLabel], besides position: Int) -> Set<String> {
        Set(labels.enumerated().filter { $0.offset != position && $0.element.chosen }.map(\.element.id))
    }
}
