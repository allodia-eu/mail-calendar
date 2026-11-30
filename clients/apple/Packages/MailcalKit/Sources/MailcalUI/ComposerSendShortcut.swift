// The composer's send shortcut, ⌘↩ (docs/sending.md).

import MailcalBindings

enum ComposerSendShortcut {
    /// The shortcut as the Send button's help names it.
    static let glyphs = "⌘↩"

    /// Whether the shortcut sends: never while Send is disabled, so the key and the button agree.
    nonisolated static func sends(sendDisabled: Bool) -> Bool {
        !sendDisabled
    }

    /// The Send button's help, "Send (⌘↩)".
    static var help: String {
        L10n.action_send_with_shortcut(shortcut: glyphs)
    }
}
