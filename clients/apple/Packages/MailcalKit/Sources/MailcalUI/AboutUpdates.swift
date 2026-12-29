// Settings → About → Updates on the Mac: what keeps this copy current, and a way to ask it now
// (docs/updates.md). Its Windows twin is SettingsView.Updates.cs.

#if os(macOS)
import MailcalBindings
import SwiftUI

struct AboutUpdatesGroup: View {
    let updater: (any MacDownloadUpdater)?

    @Environment(\.openURL) private var openURL

    var body: some View {
        switch MacUpdateChannel.resolve(hasUpdater: updater != nil) {
        case .none:
            EmptyView()
        case .appStore:
            SettingsGroup(
                heading: L10n.about_updates_heading(),
                description: L10n.about_updates_description_app_store()
            ) {
                // The App Store answers for its own apps and offers no way to ask from here.
                Button(L10n.about_updates_open_app_store()) {
                    if let page = URL(string: "macappstore://showUpdatesPage") { openURL(page) }
                }
            }
        case .download:
            if let updater {
                SettingsGroup(
                    heading: L10n.about_updates_heading(),
                    description: L10n.about_updates_description_download()
                ) {
                    Toggle(
                        L10n.about_updates_automatic(),
                        isOn: Binding(
                            get: { updater.checksAutomatically },
                            set: { updater.checksAutomatically = $0 })
                    )
                    Button(L10n.about_updates_action()) { updater.checkForUpdates() }
                        .disabled(!updater.canCheckForUpdates)
                }
            }
        }
    }
}
#endif
