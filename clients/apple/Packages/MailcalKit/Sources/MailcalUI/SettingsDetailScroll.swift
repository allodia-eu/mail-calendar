// The scrolled detail of a Settings category, the same in the three chromes (the Mac's sidebar, the
// iPad's split and the iPhone's hub): a page can scroll one of its own views into view, and say a
// passing notice at the foot of the detail, over the page, so nothing on it moves.

import SwiftUI

extension EnvironmentValues {
    /// Scrolls the category's detail to a view by its `id`.
    @Entry var settingsScroll: ScrollViewProxy?
}

/// A notice a page passes up to be drawn over the foot of its detail, `id` telling one from the
/// next though they read the same.
struct SettingsPassingNotice: Equatable {
    let id: UInt64
    let text: String
}

struct SettingsPassingNoticeKey: PreferenceKey {
    static let defaultValue: SettingsPassingNotice? = nil

    static func reduce(value: inout SettingsPassingNotice?, nextValue: () -> SettingsPassingNotice?) {
        value = nextValue() ?? value
    }
}

struct SettingsDetailScroll<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        // The reader inside the scroll view, so what is applied to this view reaches the scroll
        // view itself (`answersScrollBy`).
        ScrollView {
            ScrollViewReader { proxy in
                content.environment(\.settingsScroll, proxy)
            }
        }
        .overlayPreferenceValue(SettingsPassingNoticeKey.self, alignment: .bottom) { notice in
            if let notice {
                Text(notice.text)
                    .font(.callout)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)
                    .background(.regularMaterial, in: Capsule())
                    .shadow(radius: 4, y: 2)
                    .padding(16)
                    .transition(.opacity)
                    .id(notice.id)
                    .accessibilityIdentifier("settings-passing-notice")
            }
        }
    }
}
