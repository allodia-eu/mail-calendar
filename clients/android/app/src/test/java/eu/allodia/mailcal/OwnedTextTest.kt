// A text field whose text its owner keeps as a String (`OwnedText.kt`): what the field shows and
// what the owner holds never part.
package eu.allodia.mailcal

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.LocalSaveableStateRegistry
import androidx.compose.runtime.saveable.SaveableStateRegistry
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTextInput
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class OwnedTextTest {
    @get:Rule val compose = createComposeRule()

    private var owned by mutableStateOf("")
    private var edits = 0
    private lateinit var text: OwnedText

    private val field get() = compose.onNodeWithTag("field")

    private fun shown(): String = field.fetchSemanticsNode().config[SemanticsProperties.EditableText].text

    private fun header(initial: String = "") {
        owned = initial
        compose.setContent {
            text = rememberOwnedText(owned, {
                edits++
                owned = it
            })
            HeaderTextField(
                text = text,
                modifier = Modifier.testTag("field"),
                placeholder = "Subject",
            )
        }
    }

    @Test
    fun what_is_typed_reaches_the_owner() {
        header()
        field.performTextInput("Lunch")
        compose.waitForIdle()
        assertEquals("Lunch", owned)
        assertEquals("Lunch", shown())
    }

    @Test
    fun the_fields_own_undo_reaches_the_owner() {
        header()
        field.performTextInput("Lunch")
        compose.waitForIdle()
        field.performTextInput(" on Friday")
        compose.waitForIdle()
        // What Ctrl+Z and the system's undo run; it does not pass through the field's transformation.
        compose.runOnIdle { text.state.undoState.undo() }
        compose.waitForIdle()
        assertEquals("", shown())
        assertEquals("", owned)
    }

    @Test
    fun a_pasted_line_break_leaves_the_owner_holding_what_is_shown() {
        header()
        field.performTextInput("Lunch\non Friday")
        compose.waitForIdle()
        assertEquals(shown(), owned)
    }

    @Test
    fun a_rewrite_by_the_owner_is_shown_and_not_heard_as_an_edit() {
        header("Lunch")
        owned = "Re: Lunch"
        compose.waitForIdle()
        assertEquals("Re: Lunch", shown())
        assertEquals(0, edits)
    }

    @Test
    fun a_password_is_not_kept_in_saved_state() {
        val registry = SaveableStateRegistry(restoredValues = null) { true }
        var password by mutableStateOf("")
        compose.setContent {
            CompositionLocalProvider(LocalSaveableStateRegistry provides registry) {
                PasswordField(password, { password = it }, "Password")
            }
        }
        compose.onNode(hasSetTextAction()).performTextInput("hunter2")
        compose.waitForIdle()
        assertEquals("hunter2", password)
        val saved = registry.performSave().entries.joinToString { (key, values) -> "$key=$values" }
        assertFalse(saved, saved.contains("hunter2"))
    }
}
