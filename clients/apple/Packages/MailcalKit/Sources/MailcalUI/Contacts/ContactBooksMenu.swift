// The contacts list's title where there is no pane beside it, which is also where the address
// books are chosen (docs/contacts-pane.md, rule 11): a pull-down listing All contacts, then each
// account's books under its address, the chosen one ticked and a read-only one locked. What is
// listed and what is chosen is the core's `ContactsSnapshot.addressBooks`; this only draws it.

import MailcalBindings
import SwiftUI

/// Whether the title offers the address books: no listed book, no menu.
func contactBooksOffered(_ books: [AddressBookGroup]) -> Bool {
    books.contains { !$0.books.isEmpty }
}

/// The title, and the address books behind it. Drawn only where `contactBooksOffered`; otherwise
/// the title is plain text.
struct ContactBooksMenu<Title: View>: View {
    let title: String
    let books: [AddressBookGroup]
    let onChoose: (AddressBookRow?) -> Void
    @ViewBuilder var label: (String) -> Title

    var body: some View {
        Menu {
            let narrowed = books.contains { $0.books.contains(where: \.selected) }
            choice(L10n.contacts_pane_all(), chosen: !narrowed) { onChoose(nil) }
            // Every group open, whatever the pane's chevrons say: a menu has no chevrons. A menu
            // item is read by its title alone, so the account is said by its section's heading.
            ForEach(books.filter { !$0.books.isEmpty }, id: \.account) { group in
                Section(group.address) {
                    ForEach(group.books, id: \.id) { book in
                        choice(
                            book.name.isEmpty ? L10n.contacts_address_book() : book.name,
                            chosen: book.selected,
                            readOnly: !book.canWrite
                        ) { onChoose(book) }
                    }
                }
            }
        } label: {
            HStack(spacing: 4) {
                label(title)
                Image(systemName: "chevron.down")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(L10n.contacts_pane_address_books())
        .accessibilityValue(title)
        .accessibilityIdentifier("ContactsBooksMenu")
    }

    /// One row: a toggle, so the menu ticks it while it is chosen; the lock when nothing can be
    /// saved into it. Choosing the chosen row again keeps it.
    private func choice(
        _ name: String,
        chosen: Bool,
        readOnly: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Toggle(isOn: Binding(get: { chosen }, set: { _ in action() })) {
            if readOnly {
                Label(name, systemImage: "lock")
            } else {
                Text(name)
            }
        }
    }
}
