// Labels on the shell (docs/labels.md): what a pick in the Labels submenu does, the picker and
// New label… sheets, and a label's search, whose query the search field shows as the core runs it
// (docs/search.md rule 15).

import MailcalBindings
import SwiftUI

extension ContentView {
    /// Opens the label picker over `rows`.
    func askLabels(_ rows: [SelectedRow]) {
        labelPicking = LabelPickerRequest(rows: rows)
    }

    /// Runs a pick in the Labels submenu over `rows` (rule 27): a label as the picker's row
    /// would, New label… in its own sheet, Manage labels… as Settings → Labels on their account.
    func pickLabels(_ item: SubmenuItem, over rows: [SelectedRow]) {
        switch item {
        case let .label(label):
            model.messageLabels(LabelPress.intent(label, rows: rows))
        case .newLabel:
            labelNaming = LabelPickerRequest(rows: rows)
        case .manageLabels:
            if let account = rows.first?.account {
                model.labelsPage(.selectAccount(account: account))
            }
            settingsCategory = .labels
        case .recentFolder, .folder:
            // A folder is the Move submenu's pick (`pickSubmenu`), never a label's.
            break
        }
    }

    /// Searches for the mail carrying `label`, within `account`.
    func searchLabel(_ account: String, _ label: LabelLook) {
        model.searchLabel(account, label)
    }

    /// The picker sheet, and the search field following the search the core has in force.
    var labelsShell: some ViewModifier {
        LabelsShell(model: model, picking: $labelPicking, naming: $labelNaming) { text in
            searchText = text
            #if os(iOS)
            searchPresented = !text.isEmpty
            #endif
        }
    }
}

private struct LabelsShell: ViewModifier {
    let model: MailboxModel
    @Binding var picking: LabelPickerRequest?
    @Binding var naming: LabelPickerRequest?
    /// Writes into the search field a query the core started, or empties it when the core left it.
    let show: (String) -> Void

    func body(content: Content) -> some View {
        content
            .sheet(item: $picking) { request in
                LabelPickerSheet(model: model, rows: request.rows)
            }
            .sheet(item: $naming) { request in
                NewLabelSheet(model: model, form: NewLabelForm(rows: request.rows))
            }
            .onChange(of: model.labels.searchFill) { _, fill in
                if let fill { show(fill.text) }
            }
    }
}
