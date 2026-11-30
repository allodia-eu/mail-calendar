// What a folder's list says when the server holds more of it than the device does, per
// docs/folder-pane.md rule 36. The core decides that it is true (`MoreOnServer`); these are the
// client's decisions about where and how to draw it, kept pure so they can be tested.

import MailcalBindings
import SwiftUI

enum MoreOnServerNotice {
    /// The footer sits under rows that are all there is: a list that still has local rows to
    /// page into is not at its end yet.
    static func footerShown(more: MoreOnServer?, rowCount: Int, total: UInt64) -> Bool {
        more != nil && rowCount > 0 && UInt64(rowCount) >= total
    }

    static func offersFetch(_ more: MoreOnServer) -> Bool { more.canFetchOlder }

    /// A running fetch cannot be pressed again, so a second press cannot skip a step.
    static func fetchEnabled(_ more: MoreOnServer) -> Bool { !more.fetching }

    static func fetchSpins(_ more: MoreOnServer) -> Bool { more.fetching }

    /// What VoiceOver calls the button: the spinner says nothing, so a running fetch is said in
    /// the name.
    static func fetchAccessibilityLabel(_ more: MoreOnServer) -> String {
        more.fetching ? L10n.mailbox_more_fetching() : L10n.mailbox_more_fetch()
    }

    /// The notice the empty state carries, if it can offer the fetch.
    static func emptyStateFetch(_ more: MoreOnServer?) -> MoreOnServer? {
        more.flatMap { offersFetch($0) ? $0 : nil }
    }

    static func emptyBody(_ more: MoreOnServer?) -> String {
        emptyStateFetch(more) != nil
            ? L10n.mailbox_empty_windowed_folder_body() : L10n.mailbox_empty_windowed_body()
    }
}

/// The fetch button: the label with a spinner beside it while the fetch runs.
struct FetchOlderButton: View {
    let more: MoreOnServer
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if MoreOnServerNotice.fetchSpins(more) {
                    // The button's name already says a fetch runs.
                    ProgressView().controlSize(.small).accessibilityHidden(true)
                }
                Text(L10n.mailbox_more_fetch())
            }
        }
        .disabled(!MoreOnServerNotice.fetchEnabled(more))
        .accessibilityLabel(MoreOnServerNotice.fetchAccessibilityLabel(more))
        .accessibilityIdentifier("more-on-server.fetch")
    }
}

/// The list's last row when the server holds more of the folder.
struct MoreOnServerFooter: View {
    let more: MoreOnServer
    let fetch: () -> Void
    let openSettings: () -> Void

    var body: some View {
        VStack(spacing: 8) {
            Text(L10n.mailbox_more_footer())
                .font(.footnote)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
            HStack(spacing: 12) {
                if MoreOnServerNotice.offersFetch(more) {
                    FetchOlderButton(more: more, action: fetch).buttonStyle(.bordered)
                }
                Button(L10n.mailbox_empty_change(), action: openSettings)
                    .buttonStyle(.borderless)
                    .accessibilityIdentifier("more-on-server.change")
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 12)
        .selectionDisabled()
        .listRowSeparator(.hidden)
    }
}
