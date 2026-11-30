// Settings → Automatic replies (docs/automatic-replies.md), drawn from the core's
// `AutomaticRepliesPage`: the account picker, the selected account's state or its reply's form, a
// failed re-read said above the kept form, and what the last change came to. Every control is the
// record's, drawn through the control components (docs/waiting.md), and sends an
// `AutomaticRepliesIntent`; a control the record leaves out is not drawn. The message is written in
// a sheet over the page (AutomaticReplyEditorSheet).

import MailcalBindings
import SwiftUI

struct SettingsAutomaticReplies: View {
    var model: MailboxModel

    /// The message's editor is open.
    @State private var editing = false

    private var page: AutomaticRepliesPage? { model.automaticReplies }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let page { content(page) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        // Quick work draws nothing disabled on this page (docs/waiting.md rule 8).
        .heldQuietly(while: page?.runs ?? false, for: SettingsMailRules.heldLookAfter)
        .onAppear { model.automaticRepliesPageOpened() }
        .automaticRepliesOutcomes(page?.outcome)
        .sheet(isPresented: editorShown) {
            if let message = page?.form?.message {
                AutomaticReplyEditorSheet(model: model, message: message) { editing = false }
            }
        }
    }

    /// The editor sheet, shown while it is open and the page holds a form to write in.
    private var editorShown: Binding<Bool> {
        Binding(
            get: { editing && page?.form != nil },
            set: { if !$0 { editing = false } }
        )
    }

    @ViewBuilder
    private func content(_ page: AutomaticRepliesPage) -> some View {
        if page.state == .noAccounts {
            MailRulesNote(L10n.automatic_replies_no_accounts(), id: "automatic-replies-no-accounts")
        } else {
            HStack(alignment: .bottom, spacing: 12) {
                ControlPicker(
                    title: L10n.automatic_replies_account(),
                    labels: page.accounts.map(AutomaticRepliesWords.account),
                    selected: page.accounts.firstIndex { $0.accountId == page.selected } ?? -1,
                    control: page.picker
                ) { index in
                    if page.accounts.indices.contains(index) {
                        model.automaticReplies(.selectAccount(account: page.accounts[index].accountId))
                    }
                }
                .accessibilityIdentifier("automatic-replies-account")
                Spacer(minLength: 0)
                // Beside the account it reads again, once its reply is read; after a failed
                // re-read its Try again stands in for it.
                if page.state == .read, page.readFailed == nil {
                    ControlButton(title: L10n.automatic_replies_refresh(), control: page.refresh) {
                        model.automaticReplies(.refresh)
                    }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("automatic-replies-refresh")
                }
            }
            if let lasting = page.outcome, !lasting.transient {
                AutomaticRepliesOutcomeText(outcome: lasting)
            }
            state(page)
        }
    }

    @ViewBuilder
    private func state(_ page: AutomaticRepliesPage) -> some View {
        switch page.state {
        case .noAccounts: EmptyView()
        case .loading:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text(L10n.automatic_replies_loading()).font(.callout)
            }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("automatic-replies-loading")
        case .notConnected:
            MailRulesNote(L10n.automatic_replies_not_connected(), id: "automatic-replies-not-connected")
        case .notOffered:
            MailRulesNote(L10n.automatic_replies_not_offered(), id: "automatic-replies-not-offered")
        case let .failed(failure):
            SettingsGroup(
                heading: L10n.automatic_replies_read_failed(),
                description: AutomaticRepliesWords.failure(failure)
            ) {
                failedControls(page)
            }
            .accessibilityIdentifier("automatic-replies-failed")
        case .read:
            if let failure = page.readFailed {
                // The reply as last read stays below, with what was typed on it.
                VStack(alignment: .leading, spacing: 8) {
                    Text(AutomaticRepliesWords.readAgainFailed(failure))
                        .font(.callout)
                        .foregroundStyle(.red)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("automatic-replies-read-again-failed")
                    failedControls(page)
                }
            }
            if let form = page.form {
                AutomaticRepliesFormView(model: model, form: form) { editing = true }
            }
        }
    }

    /// Try again, and the remedy the page offers beside it where Try again cannot help.
    @ViewBuilder
    private func failedControls(_ page: AutomaticRepliesPage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if page.remedy == .signInAgain, let account = page.selected {
                MailRulesNote(L10n.automatic_replies_sign_in_again_hint(), id: "automatic-replies-sign-in-again-hint")
                // Opens the browser and starts nothing on this page: held with it, never running.
                ControlButton(
                    title: L10n.automatic_replies_sign_in_again(),
                    control: ControlState(enabled: page.refresh.enabled, running: false)
                ) { model.signInThroughBrowser(account) }
                .buttonStyle(.borderedProminent)
            }
            ControlButton(title: L10n.automatic_replies_try_again(), control: page.refresh) {
                model.automaticReplies(.refresh)
            }
            .buttonStyle(.bordered)
            .accessibilityIdentifier("automatic-replies-try-again")
        }
    }
}

/// What a change came to, a line each, drawn as an error where it did not go as asked.
struct AutomaticRepliesOutcomeText: View {
    let outcome: AutomaticRepliesOutcome

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(AutomaticRepliesWords.outcome(outcome).enumerated()), id: \.offset) {
                Text($0.element)
            }
        }
        .font(.callout)
        .foregroundStyle(AutomaticRepliesWords.isFailure(outcome) ? Color.red : Color.secondary)
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("automatic-replies-outcome")
    }
}

extension AutomaticRepliesPage {
    /// Work runs on the page: a control on it running. Only then may a control that becomes held
    /// keep its look (docs/waiting.md rule 8).
    var runs: Bool {
        var controls = [picker, refresh]
        if let form {
            controls += [form.switch, form.message.control, form.save]
            controls += [
                form.start?.control, form.end?.control, form.subject?.control,
                form.audience?.control, form.discard,
            ].compactMap { $0 }
        }
        return controls.contains { $0.running }
    }
}
