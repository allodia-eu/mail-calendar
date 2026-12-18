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
    @State private var form: NewLabelForm
    @FocusState private var naming: Bool

    init(model: MailboxModel, rows: [SelectedRow]) {
        self.model = model
        self.rows = rows
        _form = State(initialValue: NewLabelForm(rows: rows))
    }

    var body: some View {
        sheet
            // Asked again on every signal a label may have moved on, and the typed name checked
            // again against what the core now holds.
            .task(id: model.labels.signals) {
                let answer = await model.labelPicker(rows)
                // A newer signal cancelled this ask; the detached read does not stop with it, and
                // its answer is older than the one now on its way.
                guard !Task.isCancelled else { return }
                picker = answer
                asked = true
                form.recheck(model)
            }
    }

    /// On the Mac a sheet is its title, its content and its buttons at the bottom, with no
    /// navigation bar; a touch screen's sheet has its bar with Done in it.
    @ViewBuilder
    private var sheet: some View {
        #if os(macOS)
        VStack(alignment: .leading, spacing: 0) {
            Text(L10n.labels_picker_title())
                .font(.headline)
                .padding([.horizontal, .top], 20)
            content.formStyle(.grouped)
            HStack {
                Spacer()
                done.keyboardShortcut(.defaultAction)
            }
            .padding([.horizontal, .bottom], 20)
        }
        .frame(width: 380)
        .frame(minHeight: 280, idealHeight: 420, maxHeight: 640)
        #else
        NavigationStack {
            content
                .navigationTitle(L10n.labels_picker_title())
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .confirmationAction) { done } }
        }
        .presentationDetents([.medium, .large])
        #endif
    }

    private var done: some View {
        Button(L10n.action_done()) { dismiss() }
            .accessibilityIdentifier("label-picker-done")
    }

    @ViewBuilder
    private var content: some View {
        if let picker {
            Form {
                Section {
                    ForEach(picker.labels, id: \.look.id) { label in
                        LabelPickerRow(label: label) {
                            model.messageLabels(LabelPress.intent(label, rows: rows))
                        }
                    }
                }
                Section { newLabel }
            }
            .accessibilityIdentifier("label-picker")
        } else if asked {
            Text(L10n.labels_not_offered())
                .foregroundStyle(.secondary)
                .padding()
        } else {
            ProgressView().controlSize(.small).padding()
        }
    }

    /// New label…, in place: the outcome is said under the field.
    private var newLabel: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                TextField(L10n.labels_picker_new(), text: $form.name)
                    .focused($naming)
                    .onSubmit(create)
                    .onChange(of: form.name) { _, _ in form.recheck(model) }
                    .accessibilityLabel(L10n.labels_new_name())
                    .accessibilityIdentifier("label-picker-new-name")
                Button(L10n.labels_create(), action: create)
                    .disabled(form.intent == nil)
                    .accessibilityIdentifier("label-picker-create")
            }
            if let problem = form.problem {
                Text(LabelsWords.problem(problem)).font(.caption).foregroundStyle(.red)
            }
            if let said = form.outcome(model) {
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

    private func create() {
        guard form.intent != nil else { return }
        form.create(model)
        form.name = ""
        form.recheck(model)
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
