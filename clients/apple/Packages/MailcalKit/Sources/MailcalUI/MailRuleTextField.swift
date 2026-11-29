// A field of the rule editor (docs/mail-rules.md rules 12 and 17): each edit is sent to the core as
// it is made, and the field keeps what is typed, taking the record's text only when the core moved
// it to something the field never sent (`MailRuleFieldText`). Its refusal is said beneath it.

import MailcalBindings
import SwiftUI

struct MailRuleTextField: View {
    /// What the field takes, for the keyboard a touch screen offers.
    enum Kind {
        case text, number, address
    }

    let label: String
    var placeholder: String?
    let text: String
    let refusal: RuleValueRefusal?
    let fields: ControlState
    var kind: Kind = .text
    let id: String
    let change: (String) -> Void

    @State private var field: MailRuleFieldText?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            #if os(iOS)
            // A form on iOS draws a field's prompt and not its label; the Mac's draws the label
            // beside the field. Where the prompt is not the label, the label goes above.
            if placeholder != nil {
                Text(label).font(.caption).foregroundStyle(.secondary).accessibilityHidden(true)
            }
            #endif
            TextField(label, text: typed, prompt: Text(placeholder ?? label))
                .textFieldStyle(.roundedBorder)
                .autocorrectionDisabled(kind != .text)
                #if os(iOS)
                .keyboardType(kind == .number ? .numberPad : kind == .address ? .emailAddress : .default)
                .textInputAutocapitalization(kind == .text ? .sentences : .never)
                #endif
                .heldAtOnce(fields)
                .accessibilityLabel(label)
                .accessibilityIdentifier(id)
            if let refusal {
                MailRuleError(MailRulesWords.refusal(refusal))
                    .accessibilityIdentifier("\(id)-refusal")
            }
        }
        .onAppear { if field == nil { field = MailRuleFieldText(text) } }
        .onChange(of: text) { _, record in field?.follow(record) }
        // Held, it took no typing; free again, it shows what the core holds.
        .onChange(of: fields.enabled) { _, free in if free { field = MailRuleFieldText(text) } }
    }

    private var typed: Binding<String> {
        Binding(
            get: { field?.text ?? text },
            set: { next in
                var current = field ?? MailRuleFieldText(text)
                let changed = current.type(next)
                field = current
                if changed, fields.enabled { change(next) }
            })
    }
}
