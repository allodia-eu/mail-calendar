// Work the person waits on that no control started: a row of the scheduling assistant whose answer
// is being asked. Part of the control components (docs/waiting.md), so it waits as every page does.

import MailcalBindings
import SwiftUI

/// The platform's spinner and its words while `control` runs, drawn only once the work has run
/// longer than `held_look_after_ms()` (docs/waiting.md rule 8), so a quick answer draws nothing.
struct ControlRunningNote: View {
    let control: ControlState
    let title: String

    @State private var shown = false

    var body: some View {
        Group {
            if control.running && shown {
                HStack(spacing: 6) {
                    ProgressView().controlSize(.small)
                    Text(title)
                }
                .accessibilityElement(children: .combine)
            }
        }
        .task(id: control.running) {
            shown = false
            guard control.running else { return }
            try? await Task.sleep(for: .milliseconds(Int(heldLookAfterMs())))
            shown = !Task.isCancelled
        }
    }
}

/// A refresh control (docs/sync-progress.md, "A refresh someone asked for shows that it is
/// working"): its glyph and words, replaced by a spinner and "Syncing" while the core says the
/// refresh runs, and held meanwhile so it cannot be pressed again.
struct ControlRefreshButton: View {
    let title: String
    var systemImage = "arrow.clockwise"
    let control: ControlState
    let action: () -> Void

    var body: some View {
        Button { if control.enabled { action() } } label: {
            ControlRefreshLabel(title: title, systemImage: systemImage, control: control)
        }
        .heldLook(control)
    }
}

/// The face of a refresh control: its own words at rest, a spinner with "Syncing" while it runs.
struct ControlRefreshLabel: View {
    let title: String
    var systemImage = "arrow.clockwise"
    let control: ControlState

    var body: some View {
        if control.running {
            Label {
                Text(L10n.action_refreshing())
            } icon: {
                ProgressView().controlSize(.small)
            }
        } else {
            Label(title, systemImage: systemImage)
        }
    }
}

extension SyncProgressSnapshot {
    /// The mail refresh, as the core says it stands.
    var mailRefresh: ControlState { requestedRefresh.mail }
}

extension ControlState {
    /// What a refresh control is before the core has said anything.
    static let refreshIdle = ControlState(enabled: true, running: false)
}
