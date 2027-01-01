// The mail list's filter and sort controls (`docs/list-view.md`): the menu the core decides, and
// the filter in force as a chip that clears it in one press.
//
// Nothing is decided here. Each item of the core's menu carries what choosing it asks for, so a
// pick sends that and the next snapshot redraws the checkmarks.

import MailcalBindings
import SwiftUI

extension MailboxModel {
    func setListFilter(_ filter: ListFilter?) {
        app?.dispatch(intent: .setListFilter(filter: filter))
    }

    func setListSort(_ sort: ListSort) {
        app?.dispatch(intent: .setListSort(sort: sort))
    }
}

extension ContentView {
    /// The menu's button, for a list's bar or header; nothing on a list that offers no menu.
    @ViewBuilder var listViewMenuButton: some View {
        if let menu = model.listMenu {
            ListViewMenuButton(
                menu: menu,
                filtered: model.listView?.filter != nil,
                onFilter: model.setListFilter,
                onSort: model.setListSort
            )
        }
    }

    /// The chip for the filter in force, or nothing.
    @ViewBuilder var listFilterChip: some View {
        if model.listMenu != nil, let filter = model.listView?.filter {
            ListFilterChip(filter: filter) { model.setListFilter(nil) }
        }
    }
}

/// One menu, read top to bottom: the filters, the sort keys, then the chosen key's two directions.
struct ListViewMenuButton: View {
    let menu: ListViewMenu
    let filtered: Bool
    let onFilter: (ListFilter?) -> Void
    let onSort: (ListSort) -> Void

    var body: some View {
        Menu {
            Section(L10n.list_view_filter_by()) {
                ForEach(menu.filters, id: \.filter) { item in
                    Toggle(isOn: pick(item.checked) { onFilter(item.choose) }) {
                        Label(ListViewWords.filter(item.filter), systemImage: ListViewWords.glyph(item.filter))
                    }
                }
            }
            Section(L10n.list_view_sort_by()) {
                ForEach(menu.sortKeys, id: \.key) { item in
                    Toggle(ListViewWords.key(item.key), isOn: pick(item.checked) { onSort(item.choose) })
                }
            }
            Section {
                ForEach(menu.directions, id: \.label) { item in
                    Toggle(ListViewWords.direction(item.label), isOn: pick(item.checked) { onSort(item.choose) })
                }
            }
        } label: {
            // Filled while a filter is in force, as Mail's own filter button is.
            Label(
                L10n.list_view_menu(),
                systemImage: filtered
                    ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease.circle"
            )
            .labelStyle(.iconOnly)
        }
        #if os(macOS)
        .menuStyle(.button)
        .buttonStyle(.borderless)
        .menuIndicator(.hidden)
        .fixedSize()
        #endif
        .help(L10n.list_view_menu())
        .accessibilityLabel(L10n.list_view_menu())
        .accessibilityIdentifier("list-view.menu")
    }

    /// A checkmark that reads the core's mark and, when toggled either way, sends the item's
    /// `choose`: the checked filter's is `nil`, which clears it.
    private func pick(_ checked: Bool, _ send: @escaping () -> Void) -> Binding<Bool> {
        Binding(get: { checked }, set: { _ in send() })
    }
}

/// The filter in force: its glyph, its name and an ×. One press shows all the mail again.
struct ListFilterChip: View {
    let filter: ListFilter
    let onClear: () -> Void

    var body: some View {
        Button(action: onClear) {
            HStack(spacing: 4) {
                Image(systemName: ListViewWords.glyph(filter))
                Text(ListViewWords.filter(filter))
                Image(systemName: "xmark").imageScale(.small)
            }
            #if os(iOS)
            // A touch target is at least 44 pt high; the capsule grows to it.
            .frame(minHeight: 44 - 2 * 7)
            #endif
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .fixedSize()
        .help(L10n.list_filter_clear())
        .accessibilityLabel(ListViewWords.filter(filter))
        .accessibilityHint(L10n.list_filter_clear())
        .accessibilityIdentifier("list-view.chip")
    }
}

/// The words and glyphs of the list's filters, keys and directions.
enum ListViewWords {
    static func filter(_ filter: ListFilter) -> String {
        switch filter {
        case .unread: L10n.list_filter_unread()
        case .flagged: L10n.list_filter_flagged()
        case .toMe: L10n.list_filter_to_me()
        case .hasFiles: L10n.list_filter_has_files()
        }
    }

    static func glyph(_ filter: ListFilter) -> String {
        switch filter {
        case .unread: "envelope.badge"
        case .flagged: "flag"
        case .toMe: "person"
        case .hasFiles: "paperclip"
        }
    }

    /// What an empty list says when the filter emptied it.
    static func empty(_ filter: ListFilter) -> String {
        switch filter {
        case .unread: L10n.list_empty_unread()
        case .flagged: L10n.list_empty_flagged()
        case .toMe: L10n.list_empty_to_me()
        case .hasFiles: L10n.list_empty_has_files()
        }
    }

    static func key(_ key: ListSortKey) -> String {
        switch key {
        case .date: L10n.list_sort_date()
        case .from: L10n.list_sort_from()
        case .subject: L10n.list_sort_subject()
        case .size: L10n.list_sort_size()
        case .importance: L10n.list_sort_importance()
        case .flag: L10n.list_sort_flag()
        }
    }

    static func direction(_ label: ListDirectionLabel) -> String {
        switch label {
        case .oldestOnTop: L10n.list_order_oldest_on_top()
        case .newestOnTop: L10n.list_order_newest_on_top()
        case .aOnTop: L10n.list_order_a_on_top()
        case .zOnTop: L10n.list_order_z_on_top()
        case .smallestOnTop: L10n.list_order_smallest_on_top()
        case .largestOnTop: L10n.list_order_largest_on_top()
        case .lowOnTop: L10n.list_order_low_on_top()
        case .highOnTop: L10n.list_order_high_on_top()
        case .unflaggedOnTop: L10n.list_order_unflagged_on_top()
        case .flaggedOnTop: L10n.list_order_flagged_on_top()
        }
    }
}
