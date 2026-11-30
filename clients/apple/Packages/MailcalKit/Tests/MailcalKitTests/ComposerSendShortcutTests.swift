// The composer's send shortcut (docs/sending.md): when ⌘↩ sends, and how Send names it.

import Testing

@testable import MailcalBindings
@testable import MailcalUI

@Suite struct ComposerSendShortcutTests {
    @Test func theShortcutSendsWhenSendIsEnabled() {
        #expect(ComposerSendShortcut.sends(sendDisabled: false))
    }

    @Test func theShortcutDoesNothingWhileSendIsDisabled() {
        #expect(!ComposerSendShortcut.sends(sendDisabled: true))
    }

    @Test func theHelpNamesTheShortcutWithItsGlyphs() {
        #expect(ComposerSendShortcut.glyphs == "⌘↩")
        #expect(ComposerSendShortcut.help == "\(L10n.action_send()) (⌘↩)")
    }
}
