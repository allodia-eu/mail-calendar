// Settings → Automatic replies on the model (docs/automatic-replies.md): the page as the core last
// drew it, read again on every `Surface::AutomaticReplies` and `Surface::Settings` signal, and what
// the page sends. Nothing here is a copy of a reply, and no rule about one is decided here.

import MailcalBindings

extension MailboxModel {
    func reloadAutomaticReplies() {
        automaticReplies = app?.automaticRepliesPage()
    }

    /// Sends a Settings → Automatic replies intent. Returns at once; the page says what runs and
    /// what it came to.
    func automaticReplies(_ intent: AutomaticRepliesIntent) {
        app?.dispatch(intent: .automaticReplies(intent: intent))
    }

    /// Sends one change to the form, the moment it is made.
    func automaticReplyChange(_ change: AutomaticReplyChange) {
        automaticReplies(.change(change: change))
    }

    /// The page came on screen: every account's reply is read again, and the page is read as it
    /// stands meanwhile.
    func automaticRepliesPageOpened() {
        app?.automaticRepliesPageOpened()
        reloadAutomaticReplies()
    }
}
