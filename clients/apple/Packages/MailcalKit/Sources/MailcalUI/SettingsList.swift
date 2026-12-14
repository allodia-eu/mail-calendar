// A Settings page's sections and lists are sections of its `Form` (`SettingsForm`), which holds
// every row to the page's width.

import SwiftUI

enum Card {
    /// Added inside a `GroupBox` to its own padding, for a card outside a Settings page (setup,
    /// onboarding): about 10 points from the card's edge on macOS, about 20 on iOS.
    static let inset: CGFloat = 6
}

/// A Settings page: a grouped `Form`, inset grouped on iPhone and iPad and System Settings' grouped
/// look on the Mac. A page draws its own, so what is applied to the page (appearing, a sheet, an
/// alert) is applied once rather than to every row.
struct SettingsForm<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        Form { content }.formStyle(.grouped)
    }
}

/// A list of rows as one section of the page's `Form`, which draws the dividers between them.
struct SettingsList<Data: RandomAccessCollection, ID: Hashable, Row: View>: View {
    let data: Data
    let id: KeyPath<Data.Element, ID>
    @ViewBuilder let row: (Data.Element) -> Row

    init(_ data: Data, id: KeyPath<Data.Element, ID>, @ViewBuilder row: @escaping (Data.Element) -> Row) {
        self.data = data
        self.id = id
        self.row = row
    }

    var body: some View {
        Section {
            ForEach(data, id: id) { row($0) }
        }
    }
}
