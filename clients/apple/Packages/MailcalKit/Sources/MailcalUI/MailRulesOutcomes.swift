// What a change on Settings → Rules came to (docs/mail-rules.md rule 21), and on Settings →
// Automatic replies (docs/automatic-replies.md rule 13): a lasting outcome as a line where the
// person is, said once to assistive technology; a transient one, a confirmation that needs no
// reading, as a passing notice over the foot of the detail, so nothing on the page moves.

import MailcalBindings
import SwiftUI

/// What a change came to, a line each, drawn as an error where it did not go as asked.
struct MailRulesOutcomeText: View {
    let outcome: RulesOutcome
    let id: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(MailRulesWords.outcome(outcome).enumerated()), id: \.offset) {
                Text($0.element)
            }
        }
        .font(.callout)
        .foregroundStyle(MailRulesWords.isFailure(outcome) ? Color.red : Color.secondary)
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier(id)
    }
}

/// Says each new outcome once, by its serial: a lasting one is announced, the line being on the
/// page already; a transient one passes over the foot of the detail and is announced with it. The
/// outcome standing when the page opened was said before. Shared by every Settings page whose
/// changes come to an outcome with a serial.
private struct SettingsOutcomes: ViewModifier {
    let serial: UInt64?
    let transient: Bool
    let text: String
    let passes: Bool

    @State private var serials: MailRulesSerials?
    @State private var passing: SettingsPassingNotice?

    func body(content: Content) -> some View {
        content
            .preference(key: SettingsPassingNoticeKey.self, value: passing)
            .onAppear { serials = MailRulesSerials(opened: serial) }
            .onChange(of: serial) { _, _ in say() }
    }

    private func say() {
        guard let serial, serials?.fresh(serial) == true else { return }
        AccessibilityNotification.Announcement(text).post()
        guard passes, transient else { return }
        let notice = SettingsPassingNotice(id: serial, text: text)
        withAnimation { passing = notice }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(4))
            if passing == notice { withAnimation { passing = nil } }
        }
    }
}

extension View {
    /// Says each new outcome of the page's changes once. `passes` draws a transient one as a
    /// passing notice; the editor's never are, since a save it confirms closes it.
    func mailRulesOutcomes(_ outcome: RulesOutcome?, passes: Bool = true) -> some View {
        modifier(SettingsOutcomes(
            serial: outcome?.serial,
            transient: outcome?.transient ?? false,
            text: outcome.map { MailRulesWords.outcome($0).joined(separator: "\n") } ?? "",
            passes: passes
        ))
    }

    /// Says each new outcome of Settings → Labels once, a transient one as a passing notice that
    /// takes no room (docs/labels.md rule 20).
    func labelsOutcomes(_ outcome: LabelsOutcome?) -> some View {
        modifier(SettingsOutcomes(
            serial: outcome?.serial,
            transient: outcome?.transient ?? false,
            text: outcome.map(LabelsWords.outcome) ?? "",
            passes: true
        ))
    }

    /// Says each new outcome of Settings → Automatic replies once, a transient one as a passing
    /// notice that takes no room (docs/automatic-replies.md rule 13).
    func automaticRepliesOutcomes(_ outcome: AutomaticRepliesOutcome?) -> some View {
        modifier(SettingsOutcomes(
            serial: outcome?.serial,
            transient: outcome?.transient ?? false,
            text: outcome.map { AutomaticRepliesWords.outcome($0).joined(separator: "\n") } ?? "",
            passes: true
        ))
    }
}
