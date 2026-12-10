// Settings → Rules on the model (docs/mail-rules.md): the page and the editor as the core last drew
// them, read again on every `Surface::Rules` and `Surface::Settings` signal, and what the page
// sends. Nothing here is a copy of a rule, and no rule about one is decided here.

import MailcalBindings

/// The page and the editor as last read.
struct MailRulesState {
    /// `rules_page()`, or `nil` before the core has opened.
    var page: RulesPage?
    /// `rule_editor()` while the core holds one open.
    var editor: RuleEditor?
    /// Counts `Surface::Reading` signals, which bring an account's answer to whether it offers
    /// rules (rule 24). ``MailboxModel/rulesOffered(_:)`` reads it, so a view that asked draws
    /// again when the answer arrives.
    var readingSignals = 0
}

extension MailboxModel {
    func reloadMailRules() {
        mailRules.page = app?.rulesPage()
        mailRules.editor = app?.ruleEditor()
    }

    /// Sends a Settings → Rules intent. Returns at once; the page says what runs and what it came
    /// to.
    func rules(_ intent: RulesIntent) {
        app?.dispatch(intent: .rules(intent: intent))
    }

    /// Whether `account` offers rules: what puts Create rule on a message's menus
    /// (`docs/mail-rules.md`, rule 24).
    func rulesOffered(_ account: String) -> Bool {
        _ = mailRules.readingSignals
        return app?.rulesOffered(account: account) ?? false
    }

    /// Opens the rule editor on a rule the core makes from the message, in Settings → Rules, which
    /// draws it (`docs/mail-rules.md`, rule 23).
    func createRule(_ account: String, _ key: String) {
        rules(.newFromMessage(account: account, key: key))
        settingsRequest = .rules
    }

    /// Sends one edit in the open editor, the moment it is made.
    func ruleChange(_ change: RuleEditorChange) {
        rules(.change(change: change))
    }

    /// The page came on screen: the core asks every account again and reads the selected one's
    /// rules, and the page is read as it stands meanwhile.
    func rulesPageOpened() {
        app?.rulesPageOpened()
        reloadMailRules()
    }

    /// The page was left, or Settings closed: nothing is asked until it opens again.
    func rulesPageClosed() {
        app?.rulesPageClosed()
    }
}
