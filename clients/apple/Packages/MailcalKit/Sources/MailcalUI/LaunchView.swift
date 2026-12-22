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
/// stay unreadable at a Retry also get what a person can do about it (docs/boot-sequence.md, rule 4).
struct LaunchFailureView: View {
    let model: MailboxModel
    let failure: LaunchFailure

    @State private var confirmingRemoval = false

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

    /// Whether the app offers to remove the stored accounts itself. Only where nothing outside it
    /// can: an iPhone or iPad has no Keychain Access, and keeps the items of a deleted app.
    static func offersRemoval(from failure: LaunchFailure, retried: Bool) -> Bool {
        #if os(macOS)
        false
        #else
        retried && failure == .accountsUnreadable
        #endif
    }

    private var reason: String {
        switch failure {
        case .accountsUnreadable: L10n.status_accounts_unreadable()
        case .coreFailed(let reason): L10n.status_connect_failed(error: reason)
        }
    }

    var body: some View {
        let wayOut = Self.wayOut(of: failure, retried: model.launchRetried)
        // Scrolls, because the way out outgrows a small window or a large text size.
        ScrollView {
            ContentUnavailableView {
                Label(reason, systemImage: "exclamationmark.triangle")
            } description: {
                if model.launchRemovalRefused {
                    Text(L10n.status_accounts_unreadable_remove_failed()).foregroundStyle(.red)
                }
                ForEach(wayOut, id: \.self) { Text($0).textSelection(.enabled) }
            } actions: {
                Button(L10n.action_retry()) { model.retryLaunch() }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                if !wayOut.isEmpty, let page = Self.helpPage {
                    Link(destination: page) {
                        Text(L10n.status_accounts_unreadable_help()).launchActionTarget()
                    }
                }
                if Self.offersRemoval(from: failure, retried: model.launchRetried) {
                    removal
                }
            }
        }
        // Centred when it all fits, and from its first line when it does not.
        .defaultScrollAnchor(.center, for: .alignment)
        // A new failure is read from its first line: an attempt can fail before this view leaves the
        // screen, and it would keep the last one's place.
        .id([model.launchRetried, model.launchRemovalRefused])
    }

    private var removal: some View {
        Button(role: .destructive) {
            confirmingRemoval = true
        } label: {
            Text(L10n.action_remove_stored_accounts()).launchActionTarget()
        }
        .buttonStyle(.borderless)
        // An `alert`, not a `confirmationDialog`: iPadOS presents the latter as a popover, which
        // drops the `.cancel` button.
        .alert(L10n.remove_stored_accounts_title(), isPresented: $confirmingRemoval) {
            Button(L10n.action_remove(), role: .destructive) { model.removeStoredAccounts() }
            Button(L10n.action_cancel(), role: .cancel) {}
        } message: {
            Text(L10n.remove_stored_accounts_message())
        }
    }
}

extension View {
    /// The size a finger needs on a phone; the Mac's pointer takes the text as it is.
    fileprivate func launchActionTarget() -> some View {
        #if os(iOS)
        frame(minWidth: 44, minHeight: 44).contentShape(Rectangle())
        #else
        self
        #endif
    }
}
