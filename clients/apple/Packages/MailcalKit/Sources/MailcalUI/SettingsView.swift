// Settings on the Mac: a window of its own beside the mailbox, as System Settings, Outlook and this
// app's Windows client have (docs/settings.md). A source-list sidebar of the categories beside the
// open category's page. The taxonomy and each category's controls are shared
// (SettingsCategory / SettingsCategoryDetail) so this chrome, the iPad two-pane and the iPhone hub
// (SettingsHubView) can't drift.

import MailcalBindings
import SwiftUI

// macOS-only: this window's `NavigationSplitView` + single-selection `List(_:selection:rowContent:)`
// use SwiftUI initializers we drive differently on iOS (SettingsHubView adapts the same taxonomy to
// a two-pane split on iPad and a hub-and-spoke on iPhone). Excluding the whole file from the iOS
// build keeps its macOS-shaped chrome from breaking the shared MailcalUI module compile there.
#if os(macOS)

/// What the main window and the Settings window ask of each other.
@MainActor
@Observable
final class SettingsWindowRequests {
    /// The category something pointed at, until the window has shown it.
    var openOn: SettingsCategory?
    /// Whether the window is on screen. While it is, the setup sheet and the question after it
    /// open over it, and a failed removal is said there.
    var isOpen = false
    /// An account removed from its page. The main window clears what it shows of it first.
    var removal: String?
}

/// The Settings window's content, over the app's one model.
public struct SettingsWindow: View {
    let model: MailboxModel
    let requests: SettingsWindowRequests

    public init(session: AppSession) {
        model = session.model
        requests = session.settingsWindow
    }

    public var body: some View {
        Group {
            // The Window menu lists this window whatever the main one shows, and Settings' own Add
            // account would set one up over accounts that could not be read.
            if model.hasLaunched {
                SettingsView(model: model, requests: requests)
            } else if let failure = model.launchFailure {
                LaunchFailureView(failure: failure, retried: model.launchRetried) {
                    model.retryLaunch()
                }
            } else {
                LaunchView()
            }
        }
        .preferredColorScheme(AppearanceMode.colorScheme(model.appearance))
    }
}

struct SettingsView: View {
    var model: MailboxModel
    let requests: SettingsWindowRequests

    @Environment(\.dismissWindow) private var dismissWindow
    /// The category open when the window was last closed, which it opens on next time.
    @SceneStorage("settings.category") private var lastCategory = SettingsCategory.general.rawValue
    @State private var selection = SettingsCategory.general
    /// The setup sheet is on screen, from its appearance until its dismissal has finished.
    @State private var setupSheetUp = false
    /// The widest category name in the current language, as drawn unconstrained.
    @State private var longestTitle: CGFloat = 0

    var body: some View {
        NavigationSplitView {
            List(SettingsCategory.displayed(model), selection: $selection) { category in
                Label(category.title, systemImage: category.icon).tag(category)
            }
            // The sidebar toggle stays: `.toolbar(removing: .sidebarToggle)` here makes the column
            // ignore this width and start narrower than the names.
            .navigationSplitViewColumnWidth(min: sidebarWidth, ideal: sidebarWidth)
        } detail: {
            SettingsDetailScroll {
                SettingsCategoryDetail(
                    model: model, category: selection, close: close,
                    removeAccount: { requests.removal = $0 })
            }
            .answersScrollBy()
            .settingsNotice(model, openAccount: selection == .accounts ? model.accountPage : nil)
        }
        .navigationTitle(selection.title)
        .frame(minWidth: sidebarWidth + 520, minHeight: 520)
        .background { labelMeasure }
        .modifier(AccountSetupSheets(model: model, here: true, setupSheetUp: $setupSheetUp))
        .onAppear {
            requests.isOpen = true
            show(requests.openOn ?? SettingsCategory(rawValue: lastCategory) ?? .general)
            showcaseSizeIfNeeded()
        }
        .onDisappear {
            requests.isOpen = false
            // It opens on the account list next time, not on the page it was left on.
            model.accountPage = nil
            model.accountPageNotice = nil
        }
        .onChange(of: requests.openOn) { _, category in
            if let category { show(category) }
        }
        .onChange(of: selection) { _, category in lastCategory = category.rawValue }
        // An account's page asked for from another category, a row naming the account, is shown
        // where it lives.
        .onChange(of: model.accountPage) { _, page in
            if page != nil { selection = .accounts }
        }
        // A remedy that names the own endpoint's form opens Advanced, where it is.
        .onChange(of: model.writingStyle.endpointRequest) { _, _ in selection = .advanced }
        // A category the core stops offering while it is shown is left.
        .onChange(of: SettingsCategory.displayed(model)) { _, _ in
            selection = SettingsCategory.reachable(selection, in: model)
        }
        // The last account gone takes the main window back to setup, and Settings closes.
        .onChange(of: model.needsSetup) { _, needsSetup in
            if needsSetup { close() }
        }
    }

    private func show(_ category: SettingsCategory) {
        requests.openOn = nil
        selection = SettingsCategory.reachable(category, in: model)
    }

    private func close() {
        dismissWindow(id: DesktopWindow.settings)
    }

    /// Screenshot only: the window at the store's frame, as the main window is.
    private func showcaseSizeIfNeeded() {
        guard ShowcaseMode.isOn else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            if let window = NSApplication.shared.keyWindow { ShowcaseMode.sizeForStore(window) }
        }
    }

    /// Wide enough for every category name whole: a fixed width cut the longer ones off in Dutch
    /// and German. The window's minimum grows with it, so the page keeps its width.
    ///
    /// The row's own insets, icon column and a legacy scroller take 84 pt beside the title. That is
    /// a constant rather than a reading of a drawn row: a row's width feeding the column's makes a
    /// layout loop AppKit stops with an exception.
    private var sidebarWidth: CGFloat {
        max(200, (longestTitle + 84).rounded(.up))
    }

    /// Every category name at its natural width, unseen, for `sidebarWidth`.
    private var labelMeasure: some View {
        VStack(alignment: .leading) {
            ForEach(SettingsCategory.displayed(model)) { Text($0.title) }
        }
        .fixedSize()
        .hidden()
        .accessibilityHidden(true)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { longestTitle = $0 }
    }
}

#endif
