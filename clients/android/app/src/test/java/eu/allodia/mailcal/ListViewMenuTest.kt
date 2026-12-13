// The mail list's filter and sort menu and the chip of a filter in force (docs/list-view.md).
//
// What the menu offers and what each item asks for are the core's, and its own tests hold them.
// What is the client's: the menu shows every part in order, a pick sends exactly the item's
// `choose`, and the chip is one press away from all the mail again.
package eu.allodia.mailcal

import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.ListDirectionItem
import uniffi.mailcal_bindings.ListDirectionLabel
import uniffi.mailcal_bindings.ListFilter
import uniffi.mailcal_bindings.ListFilterItem
import uniffi.mailcal_bindings.ListSort
import uniffi.mailcal_bindings.ListSortDirection
import uniffi.mailcal_bindings.ListSortKey
import uniffi.mailcal_bindings.ListSortKeyItem
import uniffi.mailcal_bindings.ListViewMenu

@RunWith(RobolectricTestRunner::class)
class ListViewMenuTest {
    @get:Rule
    val compose = createComposeRule()

    private fun text(f: (android.content.Context) -> String) = f(RuntimeEnvironment.getApplication())

    private val newest = ListSort(ListSortKey.DATE, ListSortDirection.DESCENDING)

    /** The core's menu with [checked] in force, each filter's `choose` as the core words it. */
    private fun menu(checked: ListFilter?) = ListViewMenu(
        filters = ListFilter.entries.map { ListFilterItem(it, it == checked, if (it == checked) null else it) },
        sortKeys = ListSortKey.entries.map { key ->
            val start = if (key == ListSortKey.FROM || key == ListSortKey.SUBJECT) {
                ListSortDirection.ASCENDING
            } else {
                ListSortDirection.DESCENDING
            }
            ListSortKeyItem(key, key == ListSortKey.DATE, ListSort(key, start))
        },
        directions = listOf(
            ListDirectionItem(ListDirectionLabel.OLDEST_ON_TOP, false, ListSort(ListSortKey.DATE, ListSortDirection.ASCENDING)),
            ListDirectionItem(ListDirectionLabel.NEWEST_ON_TOP, true, newest),
        ),
    )

    private fun open(checked: ListFilter?, sent: MutableList<Intent>) {
        compose.setContent { ListViewMenuButton(menu = menu(checked), filtered = checked != null, onPick = { sent += it }) }
        compose.onNodeWithContentDescription(text { L10n.list_view_menu(it) }).performClick()
    }

    @Test
    fun the_menu_shows_its_three_parts_and_a_pick_sends_what_the_item_asks_for() {
        val sent = mutableListOf<Intent>()
        open(checked = null, sent)
        compose.onNodeWithText(text { L10n.list_view_filter_by(it) }).assertExists()
        compose.onNodeWithText(text { L10n.list_view_sort_by(it) }).assertExists()
        compose.onNodeWithText(text { L10n.list_sort_date(it) }).assertIsSelected()
        compose.onNodeWithText(text { L10n.list_order_newest_on_top(it) }).assertIsSelected()
        compose.onNodeWithText(text { L10n.list_filter_unread(it) }).performClick()
        assertEquals(listOf<Intent>(Intent.SetListFilter(ListFilter.UNREAD)), sent)
    }

    @Test
    fun a_sort_key_sends_its_starting_direction() {
        val sent = mutableListOf<Intent>()
        open(checked = null, sent)
        compose.onNodeWithText(text { L10n.list_sort_from(it) }).performClick()
        assertEquals(
            listOf<Intent>(Intent.SetListSort(ListSort(ListSortKey.FROM, ListSortDirection.ASCENDING))),
            sent,
        )
    }

    @Test
    fun choosing_the_checked_filter_clears_it() {
        val sent = mutableListOf<Intent>()
        open(checked = ListFilter.FLAGGED, sent)
        compose.onNodeWithText(text { L10n.list_filter_flagged(it) }).assertIsSelected().performClick()
        assertEquals(listOf<Intent>(Intent.SetListFilter(null)), sent)
    }

    @Test
    fun the_chip_names_its_filter_and_one_press_clears_it() {
        var cleared = 0
        compose.setContent { ListFilterChip(filter = ListFilter.HAS_FILES, onClear = { cleared++ }) }
        compose.onNodeWithTag("list-filter-chip").assertExists()
        compose.onNodeWithText(text { L10n.list_filter_has_files(it) }).performClick()
        assertEquals(1, cleared)
    }
}
