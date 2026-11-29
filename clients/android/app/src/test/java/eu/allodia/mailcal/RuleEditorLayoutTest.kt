// How the rule editor's rows sit and where focus goes (docs/mail-rules.md rules 12 to 15): a focused
// field keeps its refusal in view, the folder picker reads as the folder's path once closed and says
// "Choose a folder" once, the remove button is level with the kind picker, and "Add value" and "Add
// address" hand focus to the field they made.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.requestFocus
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.RuleConditionList
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RuleValue
import uniffi.mailcal_bindings.RuleValueRefusal
import uniffi.mailcal_bindings.RulesIntent

@RunWith(RobolectricTestRunner::class)
class RuleEditorLayoutTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private var editor by mutableStateOf(ruleEditor())

    /** The core's answer to an add: one more empty value or address on the row. */
    private fun respond(intent: RulesIntent) {
        val change = (intent as? RulesIntent.Change)?.change ?: return
        editor = when (change) {
            is RuleEditorChange.AddValue -> editor.copy(
                conditions = editor.conditions.map { it.copy(values = it.values + RuleValue("", null), canRemoveValue = true) },
            )
            is RuleEditorChange.AddAddress -> editor.copy(
                actions = editor.actions.map { it.copy(addresses = it.addresses + RuleValue("", null), canRemoveAddress = true) },
            )
            else -> editor
        }
    }

    private fun show(shown: RuleEditor) {
        editor = shown
        compose.setContent {
            Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                RuleEditorContent(editor, RulesUi(page = null, editor = editor, onIntent = ::respond))
            }
        }
        compose.waitForIdle()
    }

    @Test
    fun a_focused_field_brings_its_refusal_into_view_with_it() {
        compose.setContent {
            // The field's text fits above the fold and the line under it does not, as above a keyboard.
            Column(modifier = Modifier.height(200.dp).verticalScroll(rememberScrollState())) {
                Spacer(modifier = Modifier.height(140.dp))
                RuleTextField(
                    text = "",
                    label = L10n.rules_value(ctx),
                    refusal = RuleValueRefusal.EMPTY,
                    enabled = true,
                    tag = "field",
                ) {}
                Spacer(modifier = Modifier.height(400.dp))
            }
        }
        compose.onNodeWithTag("field").requestFocus()
        compose.waitForIdle()
        compose.onNodeWithText(L10n.rules_refusal_empty(ctx), useUnmergedTree = true).assertIsDisplayed()
    }

    @Test
    fun the_closed_folder_picker_shows_the_folder_s_path_and_the_open_list_its_indented_name() {
        show(ruleEditor(actions = listOf(moveRow(RECEIPTS_FOLDER.key))))
        val picker = compose.onNodeWithTag("${ruleActionTag(0)}-folder").performScrollTo()
        picker.assert(hasText(RECEIPTS_FOLDER.path, substring = true))
        picker.performClick()
        compose.onNodeWithText(" ${RECEIPTS_FOLDER.name}").assertExists()
    }

    @Test
    fun choose_a_folder_is_said_once() {
        show(ruleEditor(actions = listOf(moveRow(null))))
        // Exactly, so the line under it ("Choose a folder for this action.") is not counted.
        compose.onAllNodesWithText(L10n.rules_choose_folder(ctx)).assertCountEquals(1)
        compose.onNodeWithTag("${ruleActionTag(0)}-folder")
            .assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.ContentDescription))
    }

    @Test
    fun the_remove_button_is_level_with_the_kind_picker() {
        show(ruleEditor())
        val tag = ruleConditionTag(RuleConditionList.CONDITIONS, 0)
        val picker = compose.onNodeWithTag("$tag-kind").getUnclippedBoundsInRoot()
        val remove = compose.onNodeWithTag("$tag-remove").getUnclippedBoundsInRoot()
        val pickerMiddle = (picker.top + picker.bottom).value / 2
        val removeMiddle = (remove.top + remove.bottom).value / 2
        assertTrue("picker $pickerMiddle, remove $removeMiddle", abs(pickerMiddle - removeMiddle) <= 1f)
    }

    @Test
    fun add_value_gives_focus_to_the_new_field() {
        show(ruleEditor(conditions = listOf(subjectRow("invoice"))))
        val tag = ruleConditionTag(RuleConditionList.CONDITIONS, 0)
        compose.onNodeWithTag("$tag-value-0").requestFocus()
        compose.onNodeWithTag("$tag-add-value").performScrollTo().performClick()
        compose.waitForIdle()
        compose.onNodeWithTag("$tag-value-1").assertIsFocused()
    }

    @Test
    fun add_address_gives_focus_to_the_new_field() {
        show(ruleEditor(actions = listOf(forwardRow("ada@test.local"))))
        val tag = ruleActionTag(0)
        compose.onNodeWithTag("$tag-address-0").requestFocus()
        compose.onNodeWithTag("$tag-add-address").performScrollTo().performClick()
        compose.waitForIdle()
        compose.onNodeWithTag("$tag-address-1").assertIsFocused()
    }

    @Test
    fun a_new_field_is_focused_once_the_record_holds_it_and_only_then() {
        val added = NewFieldFocus()
        assertFalse(added.arrived(1))
        added.added(1)
        assertFalse("the record before the add", added.arrived(1))
        assertTrue(added.arrived(2))
        assertFalse("once", added.arrived(3))
    }
}
