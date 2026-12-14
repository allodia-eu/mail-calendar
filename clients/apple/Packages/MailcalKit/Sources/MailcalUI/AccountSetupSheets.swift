// Adding another account while the app runs: the setup form as a sheet, and the question after it.
// The main window presents them, and on the Mac the Settings window does while it is open, so the
// form opens over the window its Add account was pressed in.

import SwiftUI

struct AccountSetupSheets: ViewModifier {
    @Bindable var model: MailboxModel
    /// Whether this window presents them now. Exactly one window does at a time.
    let here: Bool
    /// The setup sheet is on screen, from its appearance until its dismissal has finished.
    @Binding var setupSheetUp: Bool
    /// After the setup sheet's dismissal has finished.
    var dismissed: () -> Void = {}

    func body(content: Content) -> some View {
        content
            // The same setup form as first-run. On success the model connects and stores the
            // account and dismisses; Cancel backs out.
            .sheet(isPresented: setupShown, onDismiss: setupDismissed) {
                AccountSetupScreen(model: model, firstRun: false)
                    // Ended by its own Cancel or Skip, never by a swipe: either may go back to a
                    // link step rather than out of setup.
                    .interactiveDismissDisabled()
                    .onAppear { setupSheetUp = true }
            }
            // The account connected: ask what to call its sender. After the add rather than
            // before, because the first screen is the address field and nothing else
            // (docs/onboarding.md) and only a connected account can be asked what its provider
            // already calls this person. Skipping is one action and leaves the account sending as a
            // bare address. One account after another: dismissed however, the next one waiting is
            // asked. Held while the setup sheet is still going away, since a sheet presented during
            // a dismissal is dropped, and the queue would then wait on a dismissal that never comes.
            .sheet(item: senderNameShown, onDismiss: model.senderNameAnswered) { prompt in
                SenderNameStepView(model: model, account: prompt.id) { model.senderNamePrompt = nil }
            }
    }

    private var setupShown: Binding<Bool> {
        Binding(get: { here && model.addingAccount }, set: { model.addingAccount = $0 })
    }

    private var senderNameShown: Binding<SenderNamePrompt?> {
        Binding(
            get: { here && !setupSheetUp ? model.senderNamePrompt : nil },
            set: { model.senderNamePrompt = $0 }
        )
    }

    private func setupDismissed() {
        setupSheetUp = false
        dismissed()
    }
}
