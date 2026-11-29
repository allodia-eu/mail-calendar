// What a change on Settings → Rules came to (docs/mail-rules.md rule 21): a lasting outcome as a
// line where the person is, said once to assistive technology; a transient one, a confirmation that
// needs no reading, as a passing notice over the foot of the detail, so nothing on the page moves.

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
/// outcome standing when the page opened was said before.
private struct MailRulesOutcomes: ViewModifier {
    let outcome: RulesOutcome?
    let passes: Bool

    @State private var serials: MailRulesSerials?
    @State private var passing: SettingsPassingNotice?

    func body(content: Content) -> some View {
        content
            .preference(key: SettingsPassingNoticeKey.self, value: passing)
            .onAppear { serials = MailRulesSerials(opened: outcome?.serial) }
            .onChange(of: outcome?.serial) { _, _ in say() }
    }

    private func say() {
        guard let outcome, serials?.fresh(outcome.serial) == true else { return }
        let text = MailRulesWords.outcome(outcome).joined(separator: "\n")
        AccessibilityNotification.Announcement(text).post()
        guard passes, outcome.transient else { return }
        let notice = SettingsPassingNotice(id: outcome.serial, text: text)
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
        modifier(MailRulesOutcomes(outcome: outcome, passes: passes))
    }
}
