// The suggestion list answers the keyboard (docs/contacts.md §4): the highlight the core starts
// on, Down and Up, Escape, and Return adding the highlighted row.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.pressKey
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.RecipientMatch
import uniffi.mailcal_bindings.RecipientSuggestions

private fun match(email: String) = RecipientMatch(email = email, displayName = "", isSaved = true)

private val TWO = listOf(match("ada@test.local"), match("adam@test.local"))

@RunWith(RobolectricTestRunner::class)
class RecipientHighlightTest {
    private fun loaded(highlighted: UInt?) =
        RecipientHighlight().also { it.load("ad", RecipientSuggestions(TWO, highlighted)) }

    @Test
    fun `a list starts on the row the core chose`() {
        assertEquals(0, loaded(0u).index)
        assertNull(loaded(null).index)
        assertNull(loaded(9u).index)
    }

    @Test
    fun `down from none goes to the first row and stops at the last`() {
        val h = loaded(null)
        assertTrue(h.down(open = true))
        assertEquals(0, h.index)
        h.down(open = true)
        h.down(open = true)
        assertEquals(1, h.index)
    }

    @Test
    fun `up from the first row clears the highlight`() {
        val h = loaded(0u)
        assertTrue(h.up(open = true))
        assertNull(h.index)
        assertNull(h.highlighted)
    }

    @Test
    fun `a closed list takes no key`() {
        val h = loaded(0u)
        assertFalse(h.down(open = false))
        assertFalse(h.up(open = false))
        assertFalse(h.escape(open = false))
        assertEquals(0, h.index)
    }

    @Test
    fun `escape closes the list until the next result`() {
        val h = loaded(0u)
        assertTrue(h.isOpen("ad", focused = true))
        assertTrue(h.escape(open = true))
        assertFalse(h.isOpen("ad", focused = true))
        h.load("ad", RecipientSuggestions(TWO, 0u))
        assertTrue(h.isOpen("ad", focused = true))
    }

    @Test
    fun `return on an answered token takes the highlight`() {
        val h = loaded(0u)
        assertEquals(EnterOutcome.Accept(TWO[0]), h.enter("ad", lookups = true))
    }

    @Test
    fun `return on a token with no highlight finishes the typed text`() {
        assertEquals(EnterOutcome.FinishTyped, loaded(null).enter("ad", lookups = true))
        assertEquals(EnterOutcome.FinishTyped, loaded(0u).enter("ad", lookups = false))
        assertEquals(EnterOutcome.FinishTyped, loaded(0u).enter("", lookups = true))
    }

    @Test
    fun `return before the lookup answers waits and never takes the stale highlight`() {
        val h = loaded(0u)
        assertEquals(EnterOutcome.Wait, h.enter("ada@test.loca", lookups = true))
        // The answer for the text now typed has no highlight: the typed text is finished.
        assertEquals(
            EnterOutcome.FinishTyped,
            h.load("ada@test.loca", RecipientSuggestions(emptyList(), null)),
        )
    }

    @Test
    fun `a waiting return adds the row the new answer highlights`() {
        val h = loaded(0u)
        h.enter("adam", lookups = true)
        assertEquals(
            EnterOutcome.Accept(TWO[1]),
            h.load("adam", RecipientSuggestions(listOf(TWO[1]), 0u)),
        )
        // Spent: a later answer decides nothing.
        assertNull(h.load("adam", RecipientSuggestions(TWO, 0u)))
    }

    @Test
    fun `a further keystroke cancels a waiting return`() {
        val h = loaded(0u)
        h.enter("adam", lookups = true)
        h.tokenChanged("adamx")
        assertNull(h.load("adam", RecipientSuggestions(TWO, 0u)))
        assertNull(h.load("adamx", RecipientSuggestions(TWO, 0u)))
    }

    @Test
    fun `a closed list is not waited for`() {
        val h = loaded(0u)
        h.escape(open = true)
        assertEquals(EnterOutcome.FinishTyped, h.enter("adam", lookups = true))
    }

    @Test
    fun `hovering a row moves the highlight there`() {
        val h = loaded(0u)
        h.hover(1)
        assertEquals("adam@test.local", h.highlighted?.email)
    }
}

@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
class RecipientFieldKeyboardTest {
    @get:Rule
    val compose = createComposeRule()

    private fun field(highlighted: UInt?): () -> String {
        var value by mutableStateOf("")
        compose.setContent {
            RecipientField(
                label = "To",
                value = value,
                onValue = { value = it },
                suggestionsFor = { RecipientSuggestions(TWO, highlighted) },
            )
        }
        return { value }
    }

    private val input get() = compose.onNodeWithTag("recipient-input-To")

    private fun typeAd() {
        input.performTextInput("ad")
        compose.waitUntil(timeoutMillis = 5_000) {
            compose.onAllNodesWithTag("recipient-suggestions").fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun press(key: Key) = input.performKeyInput { pressKey(key) }

    @Test
    fun `return adds the row the list starts on`() {
        val value = field(highlighted = 0u)
        typeAd()
        compose.onNodeWithText("ada@test.local").assertIsSelected()
        press(Key.Enter)
        assertEquals("ada@test.local, ", value())
    }

    @Test
    fun `done adds the highlighted row`() {
        val value = field(highlighted = 0u)
        typeAd()
        input.performImeAction()
        assertEquals("ada@test.local, ", value())
    }

    @Test
    fun `down moves the highlight and return adds that row`() {
        val value = field(highlighted = 0u)
        typeAd()
        press(Key.DirectionDown)
        compose.onNodeWithText("adam@test.local").assertIsSelected()
        press(Key.Enter)
        assertEquals("adam@test.local, ", value())
    }

    @Test
    fun `with no highlight return finishes the typed text`() {
        val value = field(highlighted = null)
        typeAd()
        press(Key.Enter)
        assertEquals("ad, ", value())
    }

    @Test
    fun `escape closes the list and return then finishes the typed text`() {
        val value = field(highlighted = 0u)
        typeAd()
        press(Key.Escape)
        compose.waitUntil(timeoutMillis = 5_000) {
            compose.onAllNodesWithTag("recipient-suggestions").fetchSemanticsNodes().isEmpty()
        }
        press(Key.Enter)
        assertEquals("ad, ", value())
    }
}
