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
/// try again. Never the setup form, which would read as every account having gone.
struct LaunchFailureView: View {
    let reason: String
    let retry: () -> Void

    var body: some View {
        ContentUnavailableView {
            Label(reason, systemImage: "exclamationmark.triangle")
        } actions: {
            Button(L10n.action_retry(), action: retry)
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
        }
    }
}
