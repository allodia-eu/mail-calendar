// The controls' held look (docs/waiting.md rule 8) and the switch that heads a row standing for one
// thing (a mail rule), beside ControlComponents.swift and part of the same set: every control a
// page draws from a ControlState goes through them.

import MailcalBindings
import SwiftUI

extension EnvironmentValues {
    /// On a page that opts in (`heldQuietly`), whether work runs on it and has run less than its
    /// threshold, so a control that becomes held meanwhile keeps its usual look. `nil` on a page
    /// that does not opt in, where a control is drawn as its `enabled` says.
    @Entry var heldQuiet: Bool?
}

/// One control's held look, followed across the page's draws. A control that becomes held while
/// work runs keeps its look until the page's quiet window ends; one drawn held from the start, or
/// already held when the work began, is drawn held at once. Presses are refused whenever it is
/// held, whatever it looks like.
struct HeldLook: Equatable {
    /// What one draw says: whether the control can be used, and whether the page is quiet.
    struct Moment: Equatable {
        var enabled: Bool
        var quiet: Bool
    }

    /// The last draw followed; `nil` before the first.
    private(set) var last: Moment?
    /// Held since before the page went quiet, or from its first draw: no quiet look.
    private(set) var heldBefore = true

    /// This look once `now` is drawn.
    func advanced(to now: Moment) -> HeldLook {
        var next = self
        if now.quiet, last?.quiet != true {
            next.heldBefore = !(last?.enabled ?? false)
        }
        next.last = now
        return next
    }

    /// Whether `control` is drawn as it can be used, with `now` drawn. `quiet` is `nil` on a page
    /// that does not opt in. On one that does, a running control keeps its look beside its spinner.
    func looksEnabled(_ control: ControlState, quiet: Bool?) -> Bool {
        guard let quiet else { return control.enabled }
        let look = advanced(to: Moment(enabled: control.enabled, quiet: quiet))
        if control.enabled || control.running { return true }
        return quiet && !look.heldBefore
    }
}

/// Draws `control` held as `HeldLook` says. A control looking usable while held takes no touch or
/// click, so a native control never moves to a value the core refused; its binding refuses as well.
private struct HeldLookModifier: ViewModifier {
    let control: ControlState
    @Environment(\.heldQuiet) private var quiet
    @State private var look = HeldLook()

    func body(content: Content) -> some View {
        let now = HeldLook.Moment(enabled: control.enabled, quiet: quiet ?? false)
        let looks = look.looksEnabled(control, quiet: quiet)
        content
            .disabled(!looks)
            .allowsHitTesting(control.enabled || !looks)
            .onAppear { look = look.advanced(to: now) }
            .onChange(of: now) { _, drawn in look = look.advanced(to: drawn) }
    }
}

/// Puts a page in its quiet window while `runs` (a control on it running) and for at most `after`.
private struct QuietWhileRunning: ViewModifier {
    let runs: Bool
    let after: Duration
    @State private var expired = false

    func body(content: Content) -> some View {
        content
            .environment(\.heldQuiet, runs && !expired)
            .task(id: runs) {
                expired = false
                guard runs else { return }
                try? await Task.sleep(for: after)
                if !Task.isCancelled { expired = true }
            }
    }
}

extension View {
    /// Held as `control` is, with the held look of the page it is drawn on.
    func heldLook(_ control: ControlState) -> some View {
        modifier(HeldLookModifier(control: control))
    }

    /// Held as `control` is, drawn held at once: for a text input, which would otherwise take
    /// typing the core does not receive.
    func heldAtOnce(_ control: ControlState) -> some View {
        disabled(!control.enabled)
    }

    /// Opts a page in to the quiet look (docs/waiting.md rule 8): while `runs`, a control that
    /// becomes held keeps its look until the work has run for `after`.
    func heldQuietly(while runs: Bool, for after: Duration) -> some View {
        modifier(QuietWhileRunning(runs: runs, after: after))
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
