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
