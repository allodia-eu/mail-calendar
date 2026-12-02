// The contacts pane (`docs/contacts-pane.md`): beside contacts on the Mac, the pane's column holds
// every account's address books in place of the folder tree, with the destinations still pinned
// beneath. Everything drawn is the core's `ContactsSnapshot.addressBooks`; choosing a row narrows
// the list in the core, which answers with the narrowed list and the row marked.

import MailcalBindings
import SwiftUI

/// "All contacts", then each account's address books under its address.
struct ContactsPane: View {
    var model: MailboxModel
    let toggleChevron: (Bool) -> AnyView

    var body: some View {
        // A scroll view rather than a sidebar `List`, as the calendar pane is: the list paints a
        // surface of its own, a shade apart from the material the pinned bar is drawn on.
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                row(
                    title: L10n.contacts_pane_all(), icon: "person.2",
                    selected: model.chosenAddressBook == nil, leading: 0
                ) { model.chooseAddressBook(nil) }
                .accessibilityIdentifier("ContactsPaneAll")
                ForEach(model.addressBooks, id: \.account) { group in
                    heading(group)
                    // The account's notices mark its heading here as they mark its row in the
                    // folder tree, which this pane replaces (`docs/contacts-pane.md`, rule 3).
                    AccountNoticeLine(about: model.notices(about: group.account))
                        .padding(.leading, chevronTargetWidth)
                    if group.expanded {
                        ForEach(group.books, id: \.id) { book($0, in: group) }
                    }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 6)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(L10n.contacts_pane_address_books())
        #if os(macOS)
        // One surface for the column, up under the title bar, as the calendar pane draws it.
        .background { SidebarMaterial().ignoresSafeArea(edges: .top) }
        #endif
    }

    /// An account's heading, drawn like the folder pane's account row: heavier, with its chevron.
    private func heading(_ group: AddressBookGroup) -> some View {
        Button {
            model.setAddressBookGroupExpanded(group.account, !group.expanded)
        } label: {
            HStack(spacing: 0) {
                toggleChevron(group.expanded)
                Text(group.address)
                    .fontWeight(.semibold)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: 0)
            }
            .frame(minHeight: calendarPaneRowHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(group.expanded ? L10n.a11y_collapse_folder() : L10n.a11y_expand_folder())
        #if os(macOS)
        .help(group.address)
        #endif
    }

    private func book(_ book: AddressBookRow, in group: AddressBookGroup) -> some View {
        row(
            title: book.name.isEmpty ? L10n.contacts_address_book() : book.name,
            icon: "book.closed", selected: book.selected, leading: chevronTargetWidth,
            readOnly: !book.canWrite
        ) { model.chooseAddressBook(book) }
        .accessibilityLabel(L10n.a11y_contacts_pane_book(name: book.name, account: group.address))
        .accessibilityIdentifier("ContactsPaneBook_\(book.account)_\(book.id)")
    }

    /// One choosable row, highlighted while the list is narrowed to it.
    private func row(
        title: String,
        icon: String,
        selected: Bool,
        leading: CGFloat,
        readOnly: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: icon)
                    .foregroundStyle(Color.accentColor)
                    .frame(width: 18)
                    .accessibilityHidden(true)
                Text(title).lineLimit(1).truncationMode(.tail)
                Spacer(minLength: 0)
                if readOnly {
                    Image(systemName: "lock")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .accessibilityLabel(L10n.contacts_pane_read_only())
                }
            }
            .padding(.leading, leading + 4)
            .padding(.trailing, 4)
            .frame(minHeight: calendarPaneRowHeight)
            .background(
                RoundedRectangle(cornerRadius: 5)
                    .fill(selected ? Color.accentColor.opacity(0.2) : Color.clear)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
        #if os(macOS)
        .help(title)
        #endif
    }
}
