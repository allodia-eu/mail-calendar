// The reading pane's labels (docs/labels.md rules 21, 27 and 29): every label the message carries,
// under its header, each pressed to search for it, and Labels… in the overflow where the message's
// account offers labels. A message opened from a file has no account and shows neither.

import MailcalBindings
import SwiftUI

extension ReadingView {
    /// Whether the overflow offers Labels… for this message. Asked again on every signal a label
    /// may have moved on, so Labels… appears once the account's labels load.
    var offersLabels: Bool {
        _ = model.labels.signals
        return !isFromFile && model.labelsOffered(message.account)
    }

    /// The message's labels, all of them, under the header.
    @ViewBuilder
    var readingLabels: some View {
        if !isFromFile, let labels = bodySnapshot?.labels, !labels.isEmpty {
            HeaderLabels(labels: labels) { model.searchLabel(message.account, $0) }
                #if os(macOS)
                .padding(.horizontal, readingInset)
                .padding(.top, 4)
                #endif
        }
    }

    /// The picker over this message, raised from the overflow.
    var labelPicker: some View {
        LabelPickerSheet(model: model, rows: [.message(account: message.account, key: message.key)])
    }

    #if os(macOS)
    /// Labels…, the overflow's first item. The picker opens once the popover has gone: a sheet
    /// asked for while it is leaving is not presented.
    @ViewBuilder
    var labelsOverflowItem: some View {
        if offersLabels {
            Button {
                overflowOpen = false
                DispatchQueue.main.async { labelPickerOpen = true }
            } label: {
                Label(L10n.action_labels(), systemImage: RowAction.labels.systemImage)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(.bottom, 8)
            .accessibilityIdentifier("reading-labels-item")
        }
    }
    #else
    /// Labels…, first of the More menu's actions on the message.
    @ViewBuilder
    var labelsMenuItem: some View {
        if offersLabels {
            Button { labelPickerOpen = true } label: {
                Label(L10n.action_labels(), systemImage: RowAction.labels.systemImage)
            }
            .accessibilityIdentifier("reading-labels-item")
        }
    }
    #endif
}
