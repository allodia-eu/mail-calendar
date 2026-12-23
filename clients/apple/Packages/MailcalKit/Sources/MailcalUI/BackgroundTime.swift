// The time the system gives an app that has just left the screen, for work that must not be lost.
#if os(iOS)
import MailcalBindings
import UIKit

/// Time asked of the system, until it is given back or runs out.
@MainActor
private final class BackgroundTime {
    private var task = UIBackgroundTaskIdentifier.invalid

    init(for name: String) {
        // The system ends an app that keeps the time once it has run out.
        task = UIApplication.shared.beginBackgroundTask(withName: name) { [weak self] in
            self?.giveBack()
        }
    }

    func giveBack() {
        guard task != .invalid else { return }
        UIApplication.shared.endBackgroundTask(task)
        task = .invalid
    }
}

/// Has the Keychain asked once more for each sign-in it refused: the system may end an app in the
/// background without a word, and only the renewed sign-in still works (docs/credential-record.md).
@MainActor
func storeUnsavedSignInsInBackground(_ app: MailcalApp) {
    let time = BackgroundTime(for: "store-unsaved-sign-ins")
    Task {
        let stored = await Task.detached { app.storeUnsavedSignIns() }.value
        if !stored { logAppleLifecycle(unsavedSignIn) }
        time.giveBack()
    }
}
#endif
