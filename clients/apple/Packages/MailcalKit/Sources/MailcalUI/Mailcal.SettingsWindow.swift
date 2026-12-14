// The main window's side of the Mac's Settings window (SettingsView.swift): everything that points
// at a setting sets `settingsCategory`, as on iOS, and here that opens the one window on it.

import SwiftUI

extension ContentView {
    /// Whether Settings is on screen: its window on the Mac, its presentation on iOS.
    var settingsShowing: Bool {
        #if os(macOS)
        settingsWindow.isOpen
        #else
        settingsCategory != nil
        #endif
    }
}

#if os(macOS)
struct OpensSettingsWindow: ViewModifier {
    @Binding var category: SettingsCategory?
    let requests: SettingsWindowRequests
    /// The main window's own removal, which clears what it shows of the account first.
    let removeAccount: (String) -> Void

    @Environment(\.openWindow) private var openWindow

    func body(content: Content) -> some View {
        content
            // Brings the one window forward if it is open, on the category asked for.
            .onChange(of: category) { _, asked in
                guard let asked else { return }
                requests.openOn = asked
                openWindow(id: DesktopWindow.settings)
                category = nil
            }
            .onChange(of: requests.removal) { _, account in
                guard let account else { return }
                requests.removal = nil
                removeAccount(account)
            }
    }
}
#endif
