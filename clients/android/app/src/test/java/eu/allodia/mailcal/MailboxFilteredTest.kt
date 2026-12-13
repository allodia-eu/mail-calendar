// A list a filter emptied says so and offers to clear it (docs/list-view.md, rule 10).
package eu.allodia.mailcal

import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.EmptyReason
import uniffi.mailcal_bindings.ListFilter

@RunWith(RobolectricTestRunner::class)
class MailboxFilteredTest {
    @get:Rule
    val compose = createComposeRule()

    private fun text(f: (android.content.Context) -> String) = f(RuntimeEnvironment.getApplication())

    @Test
    fun an_empty_filtered_list_names_the_filter_and_clears_it() {
        var cleared = 0
        compose.setContent {
            MailboxEmpty(
                reason = EmptyReason.Filtered(ListFilter.UNREAD),
                onOpenSettings = {},
                onClearFilter = { cleared++ },
            )
        }
        compose.onNodeWithText(text { L10n.list_empty_unread(it) }).assertExists()
        compose.onNodeWithText(text { L10n.list_filter_clear(it) }).performClick()
        assertEquals(1, cleared)
    }
}
