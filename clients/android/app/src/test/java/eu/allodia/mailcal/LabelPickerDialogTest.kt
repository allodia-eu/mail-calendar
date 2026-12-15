// The label picker as a person meets it (docs/labels.md rules 24 to 27): each label of the rows'
// account on, off or mixed, a press sending the core's own add or remove, and New label… checked
// by the core while it is typed. Fakes stand in for the core; nothing loads the cdylib.
package eu.allodia.mailcal

import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.LabelNameProblem
import uniffi.mailcal_bindings.LabelPicker
import uniffi.mailcal_bindings.LabelState
import uniffi.mailcal_bindings.MessageLabelsIntent
import uniffi.mailcal_bindings.NewLabel
import uniffi.mailcal_bindings.PickerLabel
import uniffi.mailcal_bindings.SelectedRow

@RunWith(RobolectricTestRunner::class)
class LabelPickerDialogTest {
    @get:Rule val compose = createComposeRule()

    private val ctx = RuntimeEnvironment.getApplication()
    private val rows = listOf(SelectedRow.Message("acc", "m1"))
    private val sent = mutableListOf<Intent>()
    private var closed = 0
    private var offered: LabelPicker? = LabelPicker(
        account = "acc",
        labels = listOf(
            PickerLabel(labelLook("Work"), LabelState.OFF, addsOnPress = true),
            PickerLabel(labelLook("Home"), LabelState.ON, addsOnPress = false),
            PickerLabel(labelLook("Taxes"), LabelState.MIXED, addsOnPress = true),
        ),
        maxNameLen = null,
    )
    private var answer: (String) -> NewLabel? = { if (it.isEmpty()) NewLabel.Refused(LabelNameProblem.Blank) else NewLabel.Create(it) }

    private fun show() {
        val access = LabelsAccess(picker = { offered }, check = { _, name -> answer(name) }, send = { sent += it })
        compose.setContent { LabelPickerDialog(rows, access) { closed++ } }
        compose.waitForIdle()
    }

    private fun set(add: String? = null, remove: String? = null) = Intent.MessageLabels(
        MessageLabelsIntent.Set(rows, add = listOfNotNull(add), remove = listOfNotNull(remove)),
    )

    @Test
    fun every_label_is_listed_and_a_press_sends_what_the_core_says_it_does() {
        show()
        compose.onNodeWithText("Work").assertExists()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-0").performClick()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-1").performClick()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-2").performClick()
        assertEquals(listOf(set(add = "kw:Work"), set(remove = "kw:Home"), set(add = "kw:Taxes")), sent)
        // The picker stays open for the next label.
        assertEquals(0, closed)
    }

    @Test
    fun pressing_the_same_label_again_reverses_it() {
        show()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-0").performClick()
        compose.waitForIdle()
        compose.waitUntil { compose.onAllNodesWithTag("$LABEL_PICKER_TAG-0").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("$LABEL_PICKER_TAG-0").performClick()
        assertEquals(listOf(set(add = "kw:Work"), set(remove = "kw:Work")), sent)
    }

    @Test
    fun a_new_label_is_named_checked_and_made_for_the_rows() {
        answer = { if (it == "Work" || it.isEmpty()) NewLabel.Refused(LabelNameProblem.Reserved) else NewLabel.Create(it) }
        show()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-new").performClick()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-create").assertIsNotEnabled()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-name").performTextInput("Work")
        compose.onNodeWithText(L10n.labels_name_reserved(ctx)).assertExists()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-create").assertIsNotEnabled()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-name").performTextInput("s")
        compose.onNodeWithTag("$LABEL_PICKER_TAG-create").assertIsEnabled().performClick()
        assertEquals(listOf<Intent>(Intent.MessageLabels(MessageLabelsIntent.NewOn(rows, "Works"))), sent)
        assertEquals(1, closed)
    }

    @Test
    fun a_name_an_existing_label_has_applies_that_label() {
        answer = { NewLabel.Existing("kw:work") }
        show()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-new").performClick()
        compose.onNodeWithTag("$LABEL_PICKER_TAG-name").performTextInput("WORK")
        compose.onNodeWithTag("$LABEL_PICKER_TAG-create").performClick()
        assertEquals(listOf(set(add = "kw:work")), sent)
    }

    @Test
    fun a_picker_the_core_does_not_offer_closes_at_once() {
        offered = null
        show()
        assertEquals(1, closed)
    }
}
