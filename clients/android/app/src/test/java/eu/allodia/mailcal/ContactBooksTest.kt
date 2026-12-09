// The address-book menu on a phone (docs/contacts-pane.md, rule 11): the title names the chosen
// book, the menu lists every book under its account with All contacts first, choosing one
// dispatches it, and the empty states tell a narrowed list from an empty one (rule 6).
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.AddressBookGroup
import uniffi.mailcal_bindings.AddressBookRef
import uniffi.mailcal_bindings.AddressBookRow

private fun book(account: String, id: String, name: String, write: Boolean = true, chosen: Boolean = false) =
    AddressBookRow(account = account, id = id, name = name, canWrite = write, selected = chosen)

private fun books(chosen: String? = null) = listOf(
    AddressBookGroup(
        account = "alice-id",
        address = "alice@test.local",
        expanded = true,
        books = listOf(book("alice-id", "personal", "Personal", chosen = chosen == "personal")),
    ),
    AddressBookGroup(
        account = "bob-id",
        address = "bob@test.local",
        expanded = true,
        books = listOf(
            book("bob-id", "team", "", write = false, chosen = chosen == "team"),
        ),
    ),
)

@RunWith(RobolectricTestRunner::class)
class ContactBooksTest {
    @get:Rule
    val compose = createComposeRule()

    private fun ctx(): Context = ApplicationProvider.getApplicationContext()

    @Test
    fun `the title names the chosen book, and an unnamed one by the catalog`() {
        assertEquals("Contacts", ContactBooks.title(ctx(), books()))
        assertEquals("Personal", ContactBooks.title(ctx(), books(chosen = "personal")))
        assertEquals("Address book", ContactBooks.title(ctx(), books(chosen = "team")))
        assertEquals("bob-id" to "team", ContactBooks.chosenKey(books(chosen = "team")))
        assertNull(ContactBooks.chosenKey(books()))
    }

    @Test
    fun `choosing dispatches the book, and All contacts dispatches none`() {
        assertEquals(
            AddressBookRef(account = "alice-id", addressBook = "personal"),
            ContactBooks.ref(books().first().books.first()),
        )
        assertNull(ContactBooks.ref(null))
        assertFalse("no listed book, no menu", ContactBooks.offered(emptyList()))
    }

    @Test
    fun `an empty list says whether a book or a search emptied it`() {
        assertEquals(ContactListState.NO_CONTACTS, ContactListState.of(false, "", bookChosen = false))
        assertEquals(ContactListState.BOOK_EMPTY, ContactListState.of(false, "", bookChosen = true))
        assertEquals(ContactListState.NO_RESULTS, ContactListState.of(false, "ada", bookChosen = false))
        assertEquals(
            ContactListState.NO_RESULTS_IN_BOOK,
            ContactListState.of(false, "ada", bookChosen = true),
        )
        assertEquals(ContactListState.ROWS, ContactListState.of(true, "ada", bookChosen = true))
    }

    @Test
    fun `the menu lists every book under its account and chooses through the core`() {
        val chosen = mutableListOf<AddressBookRef?>()
        compose.setContent {
            ContactsScreen(
                rows = emptyList(),
                onSearch = {},
                detailFor = { null },
                books = books(chosen = "personal"),
                onChooseBook = { chosen += it },
            )
        }
        compose.onNodeWithTag("contacts-title", useUnmergedTree = true).assertIsDisplayed()
        compose.onNodeWithText("Personal").assertIsDisplayed()
        compose.onNodeWithText("No contacts in this address book").assertIsDisplayed()

        compose.onNodeWithTag("contacts-books").performClick()
        compose.onNodeWithText("alice@test.local").assertIsDisplayed()
        compose.onNodeWithText("bob@test.local").assertIsDisplayed()
        compose.onNodeWithContentDescription("Address book, bob@test.local").assertIsDisplayed()
        compose.onNodeWithContentDescription("Read-only", useUnmergedTree = true).assertIsDisplayed()
        compose.onNodeWithContentDescription("Address book, bob@test.local").performClick()
        compose.onNodeWithTag("contacts-books").performClick()
        compose.onNodeWithContentDescription("All contacts").performClick()
        assertEquals(listOf(AddressBookRef("bob-id", "team"), null), chosen)
    }

    @Test
    fun `a search that finds nobody in the chosen book offers to search everywhere`() {
        val chosen = mutableListOf<AddressBookRef?>()
        compose.setContent {
            ContactsScreen(
                rows = emptyList(),
                onSearch = {},
                detailFor = { null },
                books = books(chosen = "personal"),
                onChooseBook = { chosen += it },
            )
        }
        compose.onNodeWithTag("contacts-search").performClick()
        compose.onNodeWithTag("contacts-search").performTextInput("ada")
        compose.onNodeWithTag("contacts-search-everywhere").performClick()
        assertEquals(listOf<AddressBookRef?>(null), chosen)
    }

    @Test
    fun `with no address book the title stands alone`() {
        compose.setContent {
            ContactsScreen(rows = emptyList(), onSearch = {}, detailFor = { null })
        }
        compose.onNodeWithText("Contacts").assertIsDisplayed()
        compose.onNodeWithTag("contacts-books").assertDoesNotExist()
    }
}
