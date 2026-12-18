// New label… over rows (docs/labels.md rule 26): the name checked as it is typed, by the check
// Settings → Labels makes, an existing label's name applying that label, and the outcome of the
// label it made. Drawn in the label picker, and as its own sheet from the Labels submenu.

import MailcalBindings
import SwiftUI

/// What New label… holds while a name is typed and sent.
@MainActor
@Observable
final class NewLabelForm {
    let rows: [SelectedRow]
    var name = ""
    private(set) var check: NewLabel?
    /// The outcome standing when a new label was last sent, so only the one it led to is said.
    private(set) var sentAfter: UInt64?

    init(rows: [SelectedRow]) {
        self.rows = rows
    }

    /// The account the rows are of; a picker or a submenu is only offered over one.
    var account: String? { rows.first?.account }

    /// What Create sends for the name typed, or `nil` while it is refused or not checked.
    var intent: MessageLabelsIntent? {
        check.flatMap { LabelPress.intent($0, rows: rows) }
    }

    /// The name is typed into a refusal the core worded.
    var problem: LabelNameProblem? {
        guard !name.isEmpty, case let .refused(problem) = check else { return nil }
        return problem
    }

    func recheck(_ model: MailboxModel) {
        guard let account, !name.isEmpty else {
            check = nil
            return
        }
        check = model.checkNewLabel(account, name)
    }

    /// Sends what Create stands for. Returns whether an outcome is to come: a name that applies
    /// an existing label leaves none.
    @discardableResult
    func create(_ model: MailboxModel) -> Bool {
        guard let intent else { return false }
        let makes = if case .newOn = intent { true } else { false }
        if makes { sentAfter = model.labels.page?.outcome?.serial ?? 0 }
        model.messageLabels(intent)
        return makes
    }

    /// The outcome of the label Create made, once the core publishes it.
    func outcome(_ model: MailboxModel) -> LabelsOutcome? {
        guard let sentAfter, let outcome = model.labels.page?.outcome, outcome.fromPicker,
            outcome.serial > sentAfter
        else { return nil }
        return outcome
    }
}

/// New label… from the Labels submenu: a name, then Create. It closes once the label is on the
/// rows, and stays to say what the account answered otherwise.
struct NewLabelSheet: View {
    var model: MailboxModel
    @State var form: NewLabelForm

    @Environment(\.dismiss) private var dismiss
    @State private var waiting = false
    @FocusState private var naming: Bool

    var body: some View {
        let outcome = form.outcome(model)
        VStack(alignment: .leading, spacing: 12) {
            Text(L10n.labels_new()).font(.headline)
            TextField(L10n.labels_new_name(), text: $form.name)
                .textFieldStyle(.roundedBorder)
                .focused($naming)
                .onSubmit(create)
                .onChange(of: form.name) { _, _ in form.recheck(model) }
                .disabled(waiting)
                .accessibilityIdentifier("new-label-name")
            if let problem = form.problem {
                Text(LabelsWords.problem(problem)).font(.caption).foregroundStyle(.red)
            }
            if let outcome {
                Text(LabelsWords.outcome(outcome))
                    .font(.caption)
                    .foregroundStyle(LabelsWords.isFailure(outcome) ? Color.red : Color.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("new-label-outcome")
            }
            HStack {
                Spacer()
                if outcome != nil {
                    Button(L10n.action_done()) { dismiss() }
                        .keyboardShortcut(.defaultAction)
                } else {
                    Button(L10n.action_cancel(), role: .cancel) { dismiss() }
                        .keyboardShortcut(.cancelAction)
                    Button(L10n.labels_create(), action: create)
                        .keyboardShortcut(.defaultAction)
                        .disabled(waiting || form.intent == nil)
                        .accessibilityIdentifier("new-label-create")
                }
            }
        }
        .padding(20)
        #if os(macOS)
        .frame(width: 340)
        #else
        .presentationDetents([.height(220)])
        #endif
        .onAppear { naming = true }
        // Made and on the rows: nothing to read, so the sheet goes.
        .onChange(of: outcome?.serial) { _, _ in
            if let outcome, outcome.transient { dismiss() }
            waiting = false
        }
    }

    private func create() {
        guard !waiting, form.intent != nil else { return }
        if form.create(model) {
            waiting = true
        } else {
            dismiss()
        }
    }
}

extension SelectedRow {
    /// The account the row is of.
    var account: String {
        switch self {
        case let .message(account, _), let .thread(account, _): account
        }
    }
}
