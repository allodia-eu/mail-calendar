// The rule editor's rows (docs/mail-rules.md rules 13 to 17): a condition or exception with its
// kind, operator, header field and values, and an action with its kind, folder, labels and
// addresses. Each draws what its record carries and sends one `RuleEditorChange` per edit; every
// pick it offers is one the record lists.

import MailcalBindings
import SwiftUI

/// One condition or exception row, numbered `index` in its `list`.
struct MailRuleConditionRowView: View {
    let list: RuleConditionList
    let index: UInt32
    let row: RuleConditionRow
    let menu: MailRuleKindMenu<RuleConditionKind>
    let problems: [RuleLoss]
    let fields: ControlState
    let send: (RuleEditorChange) -> Void

    @State private var newValue = MailRuleNewField()
    @FocusState private var focusedValue: Int?

    private var id: String {
        "rule-editor-\(list == .conditions ? "condition" : "exception")-\(index)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            MailRuleKindHeader(
                title: MailRulesWords.part(list == .conditions ? .condition(index: index) : .exception(index: index)),
                current: row.kind,
                menu: menu, word: MailRulesWords.conditionKind,
                removeTitle: list == .conditions
                    ? L10n.rules_remove_condition(number: MailRulesWords.counted(index))
                    : L10n.rules_remove_exception(number: MailRulesWords.counted(index)),
                fields: fields, id: id,
                pick: { send(.setConditionKind(list: list, row: index, kind: $0)) },
                remove: { send(.removeCondition(list: list, row: index)) })
            operatorControl
            if let header = row.header {
                MailRuleTextField(
                    label: L10n.rules_header_name(), text: header.text, refusal: header.refusal,
                    fields: fields, id: "\(id)-header"
                ) { send(.setHeader(list: list, row: index, name: $0)) }
            }
            ForEach(Array(row.values.enumerated()), id: \.offset) { value, field in
                HStack(alignment: .firstTextBaseline) {
                    MailRuleTextField(
                        label: row.sizeUnit != nil ? L10n.rules_size() : L10n.rules_value(),
                        text: field.text, refusal: field.refusal, fields: fields,
                        kind: row.sizeUnit != nil ? .number : .text, id: "\(id)-value-\(value)"
                    ) { send(.setValue(list: list, row: index, value: UInt32(value), text: $0)) }
                    .focused($focusedValue, equals: value)
                    if row.canRemoveValue {
                        MailRuleIconButton(
                            title: L10n.rules_remove_value(number: MailRulesWords.counted(UInt32(value))),
                            systemImage: "minus.circle", control: fields
                        ) { send(.removeValue(list: list, row: index, value: UInt32(value))) }
                    }
                }
            }
            sizeUnitControl
            if row.canAddValue {
                ControlButton(title: L10n.rules_add_value(), systemImage: "plus", control: fields) {
                    newValue.added(row.values.count)
                    send(.addValue(list: list, row: index))
                }
                .buttonStyle(.borderless)
                .accessibilityIdentifier("\(id)-add-value")
            }
            ForEach(Array(problems.enumerated()), id: \.offset) {
                MailRuleError(MailRulesWords.lossReason($0.element.reason))
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(id)
        .onChange(of: row.values.count) { _, count in
            if newValue.arrived(count) { focusedValue = count - 1 }
        }
    }

    /// The unit a size's number is in, both offered whatever the account.
    @ViewBuilder
    private var sizeUnitControl: some View {
        if let current = row.sizeUnit {
            Picker(
                L10n.rules_size_unit(),
                selection: Binding(
                    get: { current },
                    set: { unit in
                        if unit != current, fields.enabled {
                            send(.setSizeUnit(list: list, row: index, unit: unit))
                        }
                    })
            ) {
                ForEach(MailRulesWords.sizeUnits, id: \.self) { Text(MailRulesWords.sizeUnit($0)).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
            .heldLook(fields)
            .accessibilityIdentifier("\(id)-unit")
        }
    }

    /// Two operators side by side; more in a menu, as three words do not fit a phone's row; one
    /// said as it is.
    @ViewBuilder
    private var operatorControl: some View {
        let labels = row.operators.map(MailRulesWords.operator)
        let selected = row.operator.flatMap { row.operators.firstIndex(of: $0) } ?? -1
        if row.operators.count >= 2 {
            let picker = Picker(
                L10n.rules_part_condition(number: MailRulesWords.counted(index)),
                selection: Binding(
                    get: { selected },
                    set: { position in
                        if position != selected, fields.enabled {
                            send(.setOperator(list: list, row: index, operator: row.operators[position]))
                        }
                    })
            ) {
                ForEach(labels.indices, id: \.self) { Text(labels[$0]).tag($0) }
            }
            .labelsHidden()
            .heldLook(fields)
            .accessibilityIdentifier("\(id)-operator")
            if row.operators.count == 2 {
                picker.pickerStyle(.segmented).fixedSize()
            } else {
                picker.pickerStyle(.menu).fixedSize()
            }
        } else if let op = row.operator {
            Text(MailRulesWords.operator(op)).font(.callout)
        }
    }
}

/// One action row, numbered `index`.
struct MailRuleActionRowView: View {
    let index: UInt32
    let row: RuleActionRow
    let menu: MailRuleKindMenu<RuleActionKind>
    let folders: [RuleFolder]
    /// The editor's labels, which an Apply label row's pickers offer.
    let labels: [RuleLabel]
    let problems: [RuleLoss]
    let fields: ControlState
    let send: (RuleEditorChange) -> Void

    @State private var newAddress = MailRuleNewField()
    @FocusState private var focusedAddress: Int?

    private var id: String { "rule-editor-action-\(index)" }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            MailRuleKindHeader(
                title: MailRulesWords.part(.action(index: index)),
                current: row.kind,
                menu: menu, word: MailRulesWords.actionKind,
                removeTitle: L10n.rules_remove_action(number: MailRulesWords.counted(index)),
                fields: fields, id: id,
                pick: { send(.setActionKind(row: index, kind: $0)) },
                remove: { send(.removeAction(row: index)) })
            if row.destructive {
                Label(L10n.rules_action_delete_warning(), systemImage: "exclamationmark.triangle")
                    .font(.caption)
                    .foregroundStyle(.red)
                    .accessibilityIdentifier("\(id)-delete-warning")
            }
            if row.takesFolder { folderPicker }
            if row.takesLabels {
                MailRuleLabelPickers(index: index, row: row, offered: labels, fields: fields, id: id, send: send)
            }
            ForEach(Array(row.addresses.enumerated()), id: \.offset) { address, field in
                HStack(alignment: .firstTextBaseline) {
                    MailRuleTextField(
                        label: L10n.rules_address(), text: field.text, refusal: field.refusal,
                        fields: fields, kind: .address, id: "\(id)-address-\(address)"
                    ) { send(.setAddress(row: index, address: UInt32(address), text: $0)) }
                    .focused($focusedAddress, equals: address)
                    if row.canRemoveAddress {
                        MailRuleIconButton(
                            title: L10n.rules_remove_address(number: MailRulesWords.counted(UInt32(address))),
                            systemImage: "minus.circle", control: fields
                        ) { send(.removeAddress(row: index, address: UInt32(address))) }
                    }
                }
            }
            if row.canAddAddress {
                ControlButton(title: L10n.rules_add_address(), systemImage: "plus", control: fields) {
                    newAddress.added(row.addresses.count)
                    send(.addAddress(row: index))
                }
                .buttonStyle(.borderless)
                .accessibilityIdentifier("\(id)-add-address")
            }
            ForEach(Array(problems.enumerated()), id: \.offset) {
                MailRuleError(MailRulesWords.lossReason($0.element.reason))
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(id)
        .onChange(of: row.addresses.count) { _, count in
            if newAddress.arrived(count) { focusedAddress = count - 1 }
        }
    }

    /// The folders the record offers, each by its own name indented by its depth; closed, the
    /// chosen folder's path, else what the record says in its place. "Choose a folder" is never a
    /// pick, so the picker never shows no folder while the core keeps one.
    private var folderPicker: some View {
        let chosen = folders.firstIndex { $0.key == row.folder } ?? -1
        return VStack(alignment: .leading, spacing: 2) {
            Picker(
                selection: Binding(
                    get: { chosen },
                    set: { position in
                        if position != chosen, folders.indices.contains(position), fields.enabled {
                            send(.setFolder(row: index, folder: folders[position].key))
                        }
                    })
            ) {
                if chosen < 0 {
                    Text(row.folderPlaceholder).tag(-1).selectionDisabled()
                }
                ForEach(folders.indices, id: \.self) { position in
                    let folder = folders[position]
                    Text(String(repeating: "\u{2003}", count: Int(folder.depth)) + MailRulesWords.folder(folder))
                        .accessibilityLabel(MailRulesWords.folderPath(folder))
                        .tag(position)
                }
            } label: {
                Text(L10n.rules_choose_folder())
            } currentValueLabel: {
                // Closed, the folder's path, so two folders of one name are told apart.
                Text(folders.indices.contains(chosen) ? MailRulesWords.folderPath(folders[chosen]) : row.folderPlaceholder)
            }
            .pickerStyle(.menu)
            .labelsHidden()
            .fixedSize()
            .heldLook(fields)
            .accessibilityIdentifier("\(id)-folder")
            if row.needsFolder { MailRuleError(L10n.rules_needs_folder()) }
        }
    }
}

/// A row's number, its kind picker and, level with the picker, the button that removes the row.
struct MailRuleKindHeader<Kind: Equatable>: View {
    let title: String
    let current: Kind
    let menu: MailRuleKindMenu<Kind>
    let word: (Kind) -> String
    let removeTitle: String
    let fields: ControlState
    let id: String
    let pick: (Kind) -> Void
    let remove: () -> Void

    var body: some View {
        let kinds = menu.common + menu.more
        let selected = kinds.firstIndex(of: current) ?? -1
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(.caption).foregroundStyle(.secondary)
            HStack {
                Picker(
                    title,
                    selection: Binding(
                        get: { selected },
                        set: { position in
                            if position != selected, kinds.indices.contains(position), fields.enabled {
                                pick(kinds[position])
                            }
                        })
                ) {
                    // A kind the account no longer offers is shown as it is, and is not a pick.
                    if selected < 0 {
                        Text(word(current)).tag(-1).selectionDisabled()
                    }
                    ForEach(menu.common.indices, id: \.self) { Text(word(menu.common[$0])).tag($0) }
                    if !menu.more.isEmpty {
                        Section(L10n.rules_more_options()) {
                            ForEach(menu.more.indices, id: \.self) {
                                Text(word(menu.more[$0])).tag(menu.common.count + $0)
                            }
                        }
                    }
                }
                .pickerStyle(.menu)
                .labelsHidden()
                .fixedSize()
                .heldLook(fields)
                .accessibilityIdentifier("\(id)-kind")
                Spacer(minLength: 8)
                MailRuleIconButton(title: removeTitle, systemImage: "minus.circle", control: fields, action: remove)
                    .accessibilityIdentifier("\(id)-remove")
            }
        }
    }
}
