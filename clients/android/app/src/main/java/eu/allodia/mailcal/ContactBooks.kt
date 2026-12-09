// The address books a phone offers from the contacts screen's title (docs/contacts-pane.md, rule
// 11): what the menu lists, which one the list is narrowed to, what the list is titled, and which
// empty state it shows. Plain functions over the core's snapshot, so the JVM suite holds every
// decision; ContactBooksMenu.kt only draws them. The grouping, the order and the choice are the
// core's; nothing here filters or sorts.
package eu.allodia.mailcal

import android.content.Context
import uniffi.mailcal_bindings.AddressBookGroup
import uniffi.mailcal_bindings.AddressBookRef
import uniffi.mailcal_bindings.AddressBookRow

internal object ContactBooks {
    /** The book the list is narrowed to, or null for every contact. */
    fun chosen(groups: List<AddressBookGroup>): AddressBookRow? =
        groups.firstNotNullOfOrNull { group -> group.books.firstOrNull { it.selected } }

    /** What identifies the chosen book, so a change of choice can be noticed (rule 8). */
    fun chosenKey(groups: List<AddressBookGroup>): Pair<String, String>? =
        chosen(groups)?.let { it.account to it.id }

    /** A book's name; one the server left unnamed is called "Address book". */
    fun name(ctx: Context, book: AddressBookRow): String =
        book.name.ifEmpty { L10n.contacts_address_book(ctx) }

    /** The list's title: the chosen book's name, so a narrowed list never passes for the whole one. */
    fun title(ctx: Context, groups: List<AddressBookGroup>): String =
        chosen(groups)?.let { name(ctx, it) } ?: L10n.contacts_title(ctx)

    /** What a book row says to a screen reader: the book, and the account it belongs to. */
    fun spoken(ctx: Context, group: AddressBookGroup, book: AddressBookRow): String =
        L10n.a11y_contacts_pane_book(ctx, name(ctx, book), group.address)

    /** What choosing [book] dispatches; null is All contacts. */
    fun ref(book: AddressBookRow?): AddressBookRef? =
        book?.let { AddressBookRef(account = it.account, addressBook = it.id) }

    /** Whether there is anything to choose between: no listed book, no menu. */
    fun offered(groups: List<AddressBookGroup>): Boolean = groups.any { it.books.isNotEmpty() }
}

/**
 * What the list shows. The empty states are different sentences on purpose: "No contacts yet" to
 * someone who has searched, or chosen one book, reads as though their contacts had vanished.
 */
internal enum class ContactListState {
    ROWS,
    NO_CONTACTS,
    NO_RESULTS,
    BOOK_EMPTY,

    /** A search inside the chosen book found nobody; the way out is to search every contact. */
    NO_RESULTS_IN_BOOK,
    ;

    companion object {
        fun of(hasRows: Boolean, query: String, bookChosen: Boolean): ContactListState = when {
            hasRows -> ROWS
            query.isBlank() && !bookChosen -> NO_CONTACTS
            query.isBlank() -> BOOK_EMPTY
            !bookChosen -> NO_RESULTS
            else -> NO_RESULTS_IN_BOOK
        }
    }
}
