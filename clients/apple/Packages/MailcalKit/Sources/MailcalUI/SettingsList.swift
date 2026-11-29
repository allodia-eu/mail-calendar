// The card every page draws its sections and lists in: a `GroupBox`, its content inset by one
// measure, so a section's text and a list row's text start at the same distance from the edge.

import SwiftUI

enum Card {
    /// Added inside a `GroupBox` to its own padding: about 10 points from the card's edge on macOS,
    /// as System Settings' grouped lists, and about 20 on iOS, as an inset grouped list.
    static let inset: CGFloat = 6
}

/// A list of rows in a card, a divider between each two, the rows and dividers inset as a card's
/// content is. Each row pads itself vertically.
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
        GroupBox {
            VStack(alignment: .leading, spacing: 0) {
                let first = data.first?[keyPath: id]
                ForEach(data, id: id) { element in
                    if element[keyPath: id] != first { Divider() }
                    row(element)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Card.inset)
        }
    }
}
