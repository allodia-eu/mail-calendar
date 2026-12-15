// A row's labels (docs/labels.md rules 21 and 22): the chips the core gave, then "+N" for the ones
// it left out, drawn and never counted here; a press names the label's id.
package eu.allodia.mailcal

import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

@RunWith(RobolectricTestRunner::class)
class LabelChipsTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val pressed = mutableListOf<String>()

    private fun show(more: UInt, vararg names: String) {
        compose.setContent {
            LabelChips(names.map { labelLook(it) }, more, "labels") { pressed += it.id }
        }
        compose.waitForIdle()
    }

    @Test
    fun the_more_count_is_the_core_s_and_says_how_many_in_words() {
        assertNull(moreLabels(ctx, 0u))
        assertEquals(MoreLabels("+1", L10n.labels_more_description(ctx, 1)), moreLabels(ctx, 1u))
        assertEquals(MoreLabels("+4", L10n.labels_more_description(ctx, 4)), moreLabels(ctx, 4u))
        assertEquals("1 more label", moreLabels(ctx, 1u)?.description)
        assertEquals("4 more labels", moreLabels(ctx, 4u)?.description)
    }

    @Test
    fun a_chip_is_drawn_for_each_label_and_plus_n_for_the_rest() {
        show(2u, "Work", "Home", "Taxes")
        compose.onAllNodesWithTag("labels-0").assertCountEquals(1)
        compose.onNodeWithText("Work").assertIsDisplayed()
        compose.onNodeWithText("Taxes").assertIsDisplayed()
        compose.onNodeWithTag("labels-more").assertIsDisplayed()
        compose.onNodeWithText("+2").assertIsDisplayed()
        compose.onNode(hasContentDescription("2 more labels")).assertIsDisplayed()
    }

    @Test
    fun no_plus_n_is_drawn_when_the_core_left_nothing_out() {
        show(0u, "Work")
        compose.onNodeWithTag("labels-more").assertDoesNotExist()
    }

    @Test
    fun a_press_on_a_chip_names_that_label() {
        show(0u, "Work", "Home")
        compose.onNodeWithTag("labels-1").performClick()
        assertEquals(listOf("kw:Home"), pressed)
    }

    @Test
    fun a_row_with_no_labels_draws_nothing() {
        show(0u)
        compose.onNodeWithTag("labels").assertDoesNotExist()
    }
}
