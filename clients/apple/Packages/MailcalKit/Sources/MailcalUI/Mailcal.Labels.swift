// Labels on the shell (docs/labels.md): the picker raised from the row menu, the command bar and
// the selection bar, and a label's search, whose query the search field shows as the core runs it
// (docs/search.md rule 15).

import MailcalBindings
import SwiftUI

extension ContentView {
    /// Opens the label picker over `rows`.
    func askLabels(_ rows: [SelectedRow]) {
        labelPicking = LabelPickerRequest(rows: rows)
    }

    /// Searches for the mail carrying `label`, within `account`.
    func searchLabel(_ account: String, _ label: LabelLook) {
        model.searchLabel(account, label)
    }

    /// The picker sheet, and the search field following a label's search.
    var labelsShell: some ViewModifier {
        LabelsShell(model: model, picking: $labelPicking) { query in
            model.searchField.adopted(query)
            searchText = query
            #if os(iOS)
            searchPresented = true
            #endif
        }
    }
}

private struct LabelsShell: ViewModifier {
    let model: MailboxModel
    @Binding var picking: LabelPickerRequest?
    /// Shows the query of a search the core started.
    let show: (String) -> Void

    func body(content: Content) -> some View {
        content
            .sheet(item: $picking) { request in
                LabelPickerSheet(model: model, rows: request.rows)
            }
            .onChange(of: model.labels.searchShown) { _, shown in
                if let shown { show(shown.query) }
            }
    }
}
