// What the window shows while the core opens the mailbox at launch (docs/boot-sequence.md).

import MailcalBindings
import SwiftUI

/// A blank page, then, once the open has outlasted the core's threshold, a progress indicator and
/// what it is waiting for. A normal open ends inside the threshold, so most launches never see it.
struct LaunchView: View {
    @State private var showsStatus = false

    var body: some View {
        VStack(spacing: 12) {
            if showsStatus {
                ProgressView()
                Text(L10n.status_opening_mailbox())
                    .foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task {
            try? await Task.sleep(for: .milliseconds(Int(launchStatusAfterMs())))
            showsStatus = true
        }
    }
}

/// What the window shows when the launch stopped before it had a mailbox to open: why, and a way to
/// try again. Never the setup form, which would read as every account having gone. Accounts that
/// stay unreadable at a Retry also get what a person can do about it, which is outside the app:
/// nothing here clears anything.
struct LaunchFailureView: View {
    let failure: LaunchFailure
    let retried: Bool
    let retry: () -> Void

    static let helpPage = URL(string: helpPageUrl(page: .storedAccountsUnreadable))

    /// What is said below the message, a paragraph each; empty when there is nothing to add.
    static func wayOut(of failure: LaunchFailure, retried: Bool) -> [String] {
        guard retried, failure == .accountsUnreadable else { return [] }
        #if os(macOS)
        // Keychain Access lists an item without a label by its service.
        let step = L10n.status_accounts_unreadable_step_macos(
            name: DevNamespace.currentKeychainService)
        #else
        let step = L10n.status_accounts_unreadable_step_ios()
        #endif
        return [L10n.status_accounts_unreadable_kept(), step]
    }

    private var reason: String {
        switch failure {
        case .accountsUnreadable: L10n.status_accounts_unreadable()
        case .coreFailed(let reason): L10n.status_connect_failed(error: reason)
        }
    }

    var body: some View {
        let wayOut = Self.wayOut(of: failure, retried: retried)
        // Scrolls, because the way out outgrows a small window or a large text size.
        ScrollView {
            ContentUnavailableView {
                Label(reason, systemImage: "exclamationmark.triangle")
            } description: {
                ForEach(wayOut, id: \.self) { Text($0).textSelection(.enabled) }
            } actions: {
                Button(L10n.action_retry(), action: retry)
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                if !wayOut.isEmpty, let page = Self.helpPage {
                    Link(destination: page) {
                        Text(L10n.status_accounts_unreadable_help())
                            #if os(iOS)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(Rectangle())
                            #endif
                    }
                }
            }
        }
        // Centred when it all fits, and from its first line when it does not.
        .defaultScrollAnchor(.center, for: .alignment)
    }
}
