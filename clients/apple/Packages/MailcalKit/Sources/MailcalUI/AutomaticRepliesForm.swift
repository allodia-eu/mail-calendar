// The selected account's reply as the core's form holds it (docs/automatic-replies.md rules 5 to
// 11): the switch, the start and the end, the subject, the message, who gets it, why Save is held,
// Save and Discard. A field the record leaves out is one the account cannot hold, and is not drawn.
// Every control sends one `AutomaticReplyChange` as it is made.

import MailcalBindings
import SwiftUI

struct AutomaticRepliesFormView: View {
    var model: MailboxModel
    let form: AutomaticReplyForm
    /// Opens the message's editor.
    let edit: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            GroupBox {
                VStack(alignment: .leading, spacing: 10) {
                    ControlToggle(
                        title: L10n.automatic_replies_switch(),
                        note: form.sendingNow ? L10n.automatic_replies_sending_now() : nil,
                        on: form.enabled,
                        control: form.switch
                    ) { model.automaticReplyChange(.setEnabled(enabled: $0)) }
                    .accessibilityIdentifier("automatic-replies-switch")
                    if let start = form.start { moment(.start, start) }
                    if let end = form.end { moment(.end, end) }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(Card.inset)
            }
            if let subject = form.subject {
                SettingsGroup(heading: L10n.automatic_replies_subject(), description: L10n.automatic_replies_subject_hint()) {
                    AutomaticReplySubjectField(subject: subject) {
                        model.automaticReplyChange(.setSubject(subject: $0))
                    }
                }
            }
            SettingsGroup(heading: L10n.automatic_replies_message(), description: "") {
                AutomaticReplyMessageRow(message: form.message, open: edit)
            }
            if let audience = form.audience {
                ControlPicker(
                    title: L10n.automatic_replies_audience(),
                    labels: audience.offered.map(AutomaticRepliesWords.audience),
                    selected: audience.offered.firstIndex(of: audience.selected) ?? -1,
                    control: audience.control
                ) { index in
                    if audience.offered.indices.contains(index) {
                        model.automaticReplyChange(.setAudience(audience: audience.offered[index]))
                    }
                }
                .accessibilityIdentifier("automatic-replies-audience")
            }
            if let refusal = form.refusal {
                Text(AutomaticRepliesWords.refusal(refusal))
                    .font(.callout)
                    .foregroundStyle(.red)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("automatic-replies-refusal")
            }
            HStack(spacing: 12) {
                Spacer(minLength: 0)
                if let discard = form.discard {
                    ControlButton(title: L10n.automatic_replies_discard(), control: discard) {
                        model.automaticReplies(.discard)
                    }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("automatic-replies-discard")
                }
                ControlButton(title: L10n.automatic_replies_save(), control: form.save) {
                    model.automaticReplies(.save)
                }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("automatic-replies-save")
                .accessibilityHint(form.refusal.map(AutomaticRepliesWords.refusal) ?? "")
            }
        }
    }

    /// One end of the window: its day, or what no day means at that end, and beside a day its time.
    private func moment(_ bound: AutomaticReplyBound, _ moment: AutomaticReplyMoment) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Divider()
            ControlMoment(
                names: AutomaticRepliesWords.bound(bound),
                day: moment.date,
                time: moment.time,
                today: MomentClock.today(in: model.activeZone),
                use24Hour: model.use24Hour,
                control: moment.control,
                id: bound == .start ? "automatic-replies-start" : "automatic-replies-end",
                setDay: { model.automaticReplyChange(.setDate(bound: bound, date: $0)) },
                setTime: { model.automaticReplyChange(.setTime(bound: bound, time: $0)) }
            )
        }
    }
}

/// The subject, each edit sent as it is made; the field keeps what is typed while the record
/// catches up (`MailRuleFieldText`), and takes the record's text only where the core moved it to one
/// the field never sent (another account, Discard, the reply read again).
private struct AutomaticReplySubjectField: View {
    let subject: AutomaticReplyText
    let change: (String) -> Void

    @State private var field: MailRuleFieldText?

    var body: some View {
        TextField(L10n.automatic_replies_subject(), text: typed)
            .textFieldStyle(.roundedBorder)
            .labelsHidden()
            .heldAtOnce(subject.control)
            .accessibilityLabel(L10n.automatic_replies_subject())
            .accessibilityIdentifier("automatic-replies-subject")
            .onAppear { if field == nil { field = MailRuleFieldText(subject.text) } }
            .onChange(of: subject.text) { _, record in field?.follow(record) }
            // Held, it took no typing; free again, it shows what the core holds.
            .onChange(of: subject.control.enabled) { _, free in
                if free { field = MailRuleFieldText(subject.text) }
            }
    }

    private var typed: Binding<String> {
        Binding(
            get: { field?.text ?? subject.text },
            set: { next in
                var current = field ?? MailRuleFieldText(subject.text)
                let changed = current.type(next)
                field = current
                if changed, subject.control.enabled { change(next) }
            })
    }
}

/// The message as a row: its text (`preview`), or the editor's placeholder while it has none, which
/// opens the editor. Held while the message is.
private struct AutomaticReplyMessageRow: View {
    let message: AutomaticReplyMessage
    let open: () -> Void

    var body: some View {
        let empty = message.preview.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        Button { if message.control.enabled { open() } } label: {
            HStack(spacing: 10) {
                Text(empty ? L10n.automatic_replies_message_placeholder() : message.preview)
                    .foregroundStyle(empty ? .secondary : .primary)
                    .lineLimit(4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .heldLook(message.control)
        .accessibilityLabel(L10n.automatic_replies_message())
        .accessibilityValue(empty ? "" : message.preview)
        .accessibilityIdentifier("automatic-replies-message")
    }
}
