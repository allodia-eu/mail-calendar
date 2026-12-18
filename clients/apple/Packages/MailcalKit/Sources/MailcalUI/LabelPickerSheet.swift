// The label picker over a message, a selection or a conversation (docs/labels.md rules 24 to 27):
// every label of the account, on, off or mixed for the rows, then New label…. The core decides
// each state and what a press does; the sheet asks it again whenever a label may have moved
// (`LabelsState.signals`) and never flips a box itself.

import MailcalBindings
import SwiftUI

/// The rows a picker was opened over, once per opening.
struct LabelPickerRequest: Identifiable {
    let id = UUID()
    let rows: [SelectedRow]
}

struct LabelPickerSheet: View {
    var model: MailboxModel
    let rows: [SelectedRow]

    @Environment(\.dismiss) private var dismiss
    @State private var picker: LabelPicker?
    @State private var asked = false
    @State private var newName = ""
    @State private var check: NewLabel?
    /// The outcome standing when New label… last sent, so only the one it led to is said.
    @State private var sentAfter: UInt64?
    @FocusState private var naming: Bool

    var body: some View {
        NavigationStack {
            content
                .navigationTitle(L10n.labels_picker_title())
                #if os(iOS)
                .navigationBarTitleDisplayMode(.inline)
                #endif
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) {
                        Button(L10n.action_done()) { dismiss() }
                            .accessibilityIdentifier("label-picker-done")
                    }
                }
        }
        #if os(macOS)
        .frame(minWidth: 340, idealWidth: 380, minHeight: 320, idealHeight: 440, maxHeight: 640)
        #else
        .presentationDetents([.medium, .large])
        #endif
        // Asked again on every signal a label may have moved on, and the typed name checked again
        // against what the core now holds.
        .task(id: model.labels.signals) {
            let answer = await model.labelPicker(rows)
            // A newer signal cancelled this ask; the detached read does not stop with it, and its
            // answer is older than the one now on its way.
            guard !Task.isCancelled else { return }
            picker = answer
            asked = true
            recheck()
        }
    }

    @ViewBuilder
    private var content: some View {
        if let picker {
            List {
                Section {
                    ForEach(picker.labels, id: \.look.id) { label in
                        LabelPickerRow(label: label) {
                            model.messageLabels(LabelPress.intent(label, rows: rows))
                        }
                    }
                }
                Section { newLabel(picker) }
            }
            .accessibilityIdentifier("label-picker")
        } else if asked {
            Text(L10n.labels_not_offered())
                .foregroundStyle(.secondary)
                .padding()
        } else {
            ProgressView().controlSize(.small)
        }
    }

    /// New label…: the name checked as it is typed, by the check Settings → Labels makes, where an
    /// existing label's name applies that label (rule 26).
    @ViewBuilder
    private func newLabel(_ picker: LabelPicker) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                TextField(L10n.labels_picker_new(), text: $newName)
                    .focused($naming)
                    .onSubmit(create)
                    .onChange(of: newName) { _, _ in recheck() }
                    .accessibilityLabel(L10n.labels_new_name())
                    .accessibilityIdentifier("label-picker-new-name")
                Button(L10n.labels_create(), action: create)
                    .disabled(intent == nil)
                    .accessibilityIdentifier("label-picker-create")
            }
            if !newName.isEmpty, case let .refused(problem) = check {
                Text(LabelsWords.problem(problem)).font(.caption).foregroundStyle(.red)
            }
            if let said = newLabelOutcome {
                Text(LabelsWords.outcome(said))
                    .font(.caption)
                    .foregroundStyle(LabelsWords.isFailure(said) ? Color.red : Color.secondary)
                    .accessibilityIdentifier("label-picker-outcome")
            }
        }
        #if os(iOS)
        .frame(minHeight: 44)
        #endif
    }

    /// What Create sends for the name typed, or `nil` while it is refused or not checked.
    private var intent: MessageLabelsIntent? {
        check.flatMap { LabelPress.intent($0, rows: rows) }
    }

    /// The outcome of the label New label… made, once the core publishes it.
    private var newLabelOutcome: LabelsOutcome? {
        guard let sentAfter, let outcome = model.labels.page?.outcome, outcome.change == .create,
            outcome.serial > sentAfter
        else { return nil }
        return outcome
    }

    private func recheck() {
        guard let account = picker?.account, !newName.isEmpty else {
            check = nil
            return
        }
        check = model.checkNewLabel(account, newName)
    }

    private func create() {
        guard let intent else { return }
        if case .newOn = intent { sentAfter = model.labels.page?.outcome?.serial ?? 0 }
        model.messageLabels(intent)
        newName = ""
        check = nil
    }
}

/// One label of the picker: on, off or mixed for the rows, in the platform's own mixed state.
private struct LabelPickerRow: View {
    let label: PickerLabel
    let press: () -> Void

    var body: some View {
        // Sources that disagree are the platform's own mixed state: the Mac's checkbox draws and
        // speaks it, and the touch style below draws it as a dash.
        Toggle(sources: sources, isOn: \.self) { LabelChip(look: label.look, font: .body) }
            #if os(macOS)
            .toggleStyle(.checkbox)
            #else
            .toggleStyle(LabelCheckStyle())
            #endif
            .accessibilityLabel(label.look.name)
            .accessibilityIdentifier("label-picker-row")
    }

    /// The row's state as the core gave it; a press on any of it is one press.
    private var sources: [Binding<Bool>] {
        let pressed = Binding<Bool>(get: { label.state != .off }, set: { _ in press() })
        return label.state == .mixed ? [pressed, .constant(false)] : [pressed]
    }
}

#if !os(macOS)
/// A list row with a checkmark when on and a dash when mixed, as a touch list marks a choice.
private struct LabelCheckStyle: ToggleStyle {
    @ViewBuilder
    func makeBody(configuration: Configuration) -> some View {
        // On and off are the toggle's own value; only mixed is said in words.
        if configuration.isMixed {
            row(configuration).accessibilityValue(L10n.labels_mixed())
        } else {
            row(configuration)
        }
    }

    private func row(_ configuration: Configuration) -> some View {
        Button { configuration.isOn.toggle() } label: {
            HStack {
                configuration.label
                Spacer()
                if configuration.isMixed {
                    Image(systemName: "minus").foregroundStyle(.tint)
                } else if configuration.isOn {
                    Image(systemName: "checkmark").foregroundStyle(.tint)
                }
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
#endif
