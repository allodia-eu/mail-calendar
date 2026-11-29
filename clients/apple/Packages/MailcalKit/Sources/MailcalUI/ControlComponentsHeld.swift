// The controls' held look (docs/waiting.md rule 8) and the switch that heads a row standing for one
// thing (a mail rule), beside ControlComponents.swift and part of the same set: every control a
// page draws from a ControlState goes through them.

import MailcalBindings
import SwiftUI

extension EnvironmentValues {
    /// How long a held control keeps its usual look, on a page that opts in: the core's
    /// `heldLookAfterMs()`. `nil`, the default, draws a held control held at once.
    @Entry var heldLookAfter: Duration?
}

/// Whether a control is drawn as it can be used. Presses are refused whenever it is held; on a page
/// that sets `heldLookAfter`, a held control keeps its usual look until it has been held that long
/// (`late`), and a running one keeps it throughout beside its spinner, so quick work greys nothing.
enum HeldLook {
    static func looksEnabled(_ control: ControlState, late: Bool, quiet: Bool) -> Bool {
        guard quiet else { return control.enabled }
        if control.running { return true }
        return control.enabled || !late
    }
}

/// Draws `control` held as `HeldLook` says, starting its clock each time it becomes held.
private struct HeldLookModifier: ViewModifier {
    let control: ControlState
    @Environment(\.heldLookAfter) private var after
    @State private var late = false

    func body(content: Content) -> some View {
        let held = !control.enabled
        content
            .disabled(!HeldLook.looksEnabled(control, late: late, quiet: after != nil))
            .task(id: held) {
                late = false
                guard held, let after else { return }
                try? await Task.sleep(for: after)
                if !Task.isCancelled { late = true }
            }
    }
}

extension View {
    /// Held as `control` is, with the held look of the page it is drawn on (`heldLookAfter`).
    func heldLook(_ control: ControlState) -> some View {
        modifier(HeldLookModifier(control: control))
    }
}

/// A switch heading a row that stands for one thing (a mail rule): its title, `off` beside the
/// title where it is off so the row keeps its height, and the switch at the end. It shows the
/// position being written at once, its spinner in a place kept for it so nothing beside it moves.
struct ControlSwitchTitle: View {
    let title: String
    let off: String?
    let on: Bool
    let control: ControlState
    let change: (Bool) -> Void

    var body: some View {
        HStack(spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(title).fixedSize(horizontal: false, vertical: true)
                if let off {
                    Text(off).font(.caption).foregroundStyle(.secondary)
                }
            }
            .accessibilityHidden(true)
            Spacer(minLength: 8)
            ZStack {
                if control.running { ProgressView().controlSize(.small) }
            }
            .frame(width: 18)
            Toggle(title, isOn: Binding(get: { on }, set: { if control.enabled { change($0) } }))
                .toggleStyle(.switch)
                .labelsHidden()
                .accessibilityLabel(title)
                .heldLook(control)
        }
        .frame(minHeight: 44)
    }
}
