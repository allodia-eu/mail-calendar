// The contacts screen's title, which on a phone is also where the address books are chosen
// (docs/contacts-pane.md, rule 11): a pull-down listing All contacts, then each account's books
// under its address, the chosen one ticked and a read-only one locked. The list is titled with the
// chosen book. What is listed and what is chosen is the core's (ContactBooks.kt); this draws it.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.AddressBookGroup
import uniffi.mailcal_bindings.AddressBookRef

/** The list's title, and the address-book menu behind it when there is a book to choose. */
@Composable
internal fun ContactsTitleBar(
    books: List<AddressBookGroup>,
    onChooseBook: (AddressBookRef?) -> Unit,
) {
    val ctx = LocalContext.current
    val title = ContactBooks.title(ctx, books)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 4.dp, end = 4.dp, top = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (!ContactBooks.offered(books)) {
            TitleText(title, Modifier.padding(start = 12.dp))
            return@Row
        }
        var open by remember { mutableStateOf(false) }
        Box {
            TextButton(
                onClick = { open = true },
                modifier = Modifier
                    .testTag("contacts-books")
                    .semantics {
                        onClick(label = L10n.contacts_pane_address_books(ctx)) {
                            open = true
                            true
                        }
                    },
            ) {
                TitleText(title, Modifier.weight(1f, fill = false))
                Icon(painterResource(R.drawable.ic_arrow_drop_down), contentDescription = null)
            }
            DropdownMenu(
                expanded = open,
                onDismissRequest = { open = false },
                modifier = Modifier.testTag("contacts-books-menu"),
            ) {
                val choose = { book: AddressBookRef? ->
                    open = false
                    onChooseBook(book)
                }
                BookItem(
                    text = L10n.contacts_pane_all(ctx),
                    spoken = L10n.contacts_pane_all(ctx),
                    chosen = ContactBooks.chosen(books) == null,
                    readOnly = false,
                ) { choose(null) }
                books.filter { it.books.isNotEmpty() }.forEach { group ->
                    HorizontalDivider()
                    Text(
                        text = group.address,
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    )
                    group.books.forEach { book ->
                        BookItem(
                            text = ContactBooks.name(ctx, book),
                            spoken = ContactBooks.spoken(ctx, group, book),
                            chosen = book.selected,
                            readOnly = !book.canWrite,
                        ) { choose(ContactBooks.ref(book)) }
                    }
                }
            }
        }
    }
}

@Composable
private fun TitleText(title: String, modifier: Modifier = Modifier) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleLarge,
        color = MaterialTheme.colorScheme.onSurface,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier.testTag("contacts-title"),
    )
}

/** One row of the menu: ticked while chosen, locked when nothing can be saved into it. */
@Composable
private fun BookItem(
    text: String,
    spoken: String,
    chosen: Boolean,
    readOnly: Boolean,
    onClick: () -> Unit,
) {
    val ctx = LocalContext.current
    DropdownMenuItem(
        // The book's name and its account, read once in place of the name alone (rule 10).
        text = {
            Text(
                text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.clearAndSetSemantics { contentDescription = spoken },
            )
        },
        onClick = onClick,
        leadingIcon = {
            if (chosen) {
                Icon(painterResource(R.drawable.ic_check), contentDescription = null)
            } else {
                Spacer(Modifier.size(24.dp))
            }
        },
        trailingIcon = if (readOnly) {
            {
                Icon(
                    painterResource(R.drawable.ic_lock),
                    contentDescription = L10n.contacts_pane_read_only(ctx),
                    modifier = Modifier.size(18.dp),
                )
            }
        } else {
            null
        },
        modifier = Modifier.semantics { selected = chosen },
    )
}
