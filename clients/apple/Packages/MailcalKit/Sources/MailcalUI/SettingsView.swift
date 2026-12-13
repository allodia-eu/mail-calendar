// The unified Settings screen (macOS): a categorised, Outlook-style preferences window with a
// source-list sidebar (General / Calendar / Reading / Composing / Privacy / Accounts / Advanced /
// Diagnostics) beside a detail panel per category. The taxonomy and each category's controls are
// shared (SettingsCategory / SettingsCategoryDetail) so this desktop chrome, the iPad two-pane and
// the iPhone hub (SettingsHubView) can't drift. Presented as a sheet from the mail toolbar (⌘,).
// Kept in its own file so each stays under 500 lines.

import MailcalBindings
import SwiftUI

// macOS-only: this window's `NavigationSplitView` + single-selection `List(_:selection:rowContent:)`
// use SwiftUI initializers we drive differently on iOS (SettingsHubView adapts the same taxonomy to
// a two-pane split on iPad and a hub-and-spoke on iPhone). Excluding the whole file from the iOS
// build keeps its macOS-shaped chrome from breaking the shared MailcalUI module compile there.
#if os(macOS)

struct SettingsView: View {
    var model: MailboxModel
    let close: () -> Void
    /// Removes an account by id, handed straight to `SettingsCategoryDetail`, see its own
    /// note for why removal is the shell's job rather than a direct model call.
    let removeAccount: (String) -> Void

    @State private var selection: SettingsCategory
    /// The widest category name in the current language, as drawn unconstrained.
    @State private var longestTitle: CGFloat = 0

    /// Opens on `openOn`, every caller names one, because a caller that is pointing at a
    /// specific setting must land on it. An explicit `init` because `@State`'s default cannot
    /// read another property.
    init(
        model: MailboxModel,
        close: @escaping () -> Void,
        removeAccount: @escaping (String) -> Void,
        openOn: SettingsCategory
    ) {
        self.model = model
        self.close = close
        self.removeAccount = removeAccount
        _selection = State(initialValue: SettingsCategory.reachable(openOn, in: model))
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(L10n.settings_title()).font(.title2).bold()
                Spacer()
                Button(L10n.action_done(), action: close).keyboardShortcut(.defaultAction)
            }
            .padding()
            Divider()
            NavigationSplitView {
                List(SettingsCategory.displayed(model), selection: $selection) { category in
                    Label(category.title, systemImage: category.icon).tag(category)
                }
                .navigationSplitViewColumnWidth(sidebarWidth)
            } detail: {
                SettingsDetailScroll {
                    SettingsCategoryDetail(model: model, category: selection, close: close, removeAccount: removeAccount)
                        .padding(20)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .answersScrollBy()
                .settingsNotice(model, openAccount: selection == .accounts ? model.accountPage : nil)
            }
        }
        .frame(width: sidebarWidth + 520, height: 520)
        .background { labelMeasure }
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
    }

    /// Wide enough for every category name whole: a fixed width cut the longer ones off in Dutch
    /// and German. The sheet grows with it, so the detail keeps its width.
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
