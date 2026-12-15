// What the label picker holds and sends (docs/labels.md rules 24 to 26): a press adds or removes as
// the core's `addsOnPress` says, the label shows its new state at once, and a name typed into
// New label… means what the core answered. Plain records; nothing loads the cdylib.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.LabelLook
import uniffi.mailcal_bindings.LabelNameProblem
import uniffi.mailcal_bindings.LabelState
import uniffi.mailcal_bindings.MessageLabelsIntent
import uniffi.mailcal_bindings.NewLabel
import uniffi.mailcal_bindings.PickerLabel
import uniffi.mailcal_bindings.SelectedRow
import uniffi.mailcal_bindings.Swatch

private val SWATCH = Swatch("#eeeeee", "#111111", "#cccccc")

internal fun labelLook(name: String, id: String = "kw:$name") =
    LabelLook(id = id, name = name, coloured = true, colour = "#2563eb", light = SWATCH, dark = SWATCH)

private fun picked(name: String, state: LabelState, adds: Boolean) =
    PickerLabel(look = labelLook(name), state = state, addsOnPress = adds)

class LabelPickerStateTest {
    private val rows = listOf(SelectedRow.Message("acc", "m1"), SelectedRow.Thread("acc", "t1"))

    private fun set(add: List<String> = emptyList(), remove: List<String> = emptyList()) =
        Intent.MessageLabels(MessageLabelsIntent.Set(rows, add = add, remove = remove))

    @Test
    fun a_press_adds_where_the_core_says_it_adds_and_removes_where_it_does_not() {
        val state = LabelPickerState(
            "acc",
            listOf(
                picked("Work", LabelState.OFF, adds = true),
                picked("Home", LabelState.ON, adds = false),
                picked("Mixed", LabelState.MIXED, adds = true),
            ),
            rows,
        )
        assertEquals(set(add = listOf("kw:Work")), state.press(0))
        assertEquals(set(remove = listOf("kw:Home")), state.press(1))
        assertEquals(set(add = listOf("kw:Mixed")), state.press(2))
    }

    @Test
    fun a_label_shows_its_new_state_at_once_and_the_next_press_reverses_it() {
        val state = LabelPickerState("acc", listOf(picked("Mixed", LabelState.MIXED, adds = true)), rows)
        state.press(0)
        assertEquals(LabelState.ON, state.labels[0].state)
        assertEquals(set(remove = listOf("kw:Mixed")), state.press(0))
        assertEquals(LabelState.OFF, state.labels[0].state)
        assertEquals(set(add = listOf("kw:Mixed")), state.press(0))
    }

    @Test
    fun a_press_beyond_the_list_sends_nothing() {
        assertNull(LabelPickerState("acc", emptyList(), rows).press(0))
    }

    @Test
    fun a_new_name_is_made_and_applied_an_existing_one_is_applied_and_a_refusal_is_not_sent() {
        assertEquals(
            NewLabelAnswer.Ready(Intent.MessageLabels(MessageLabelsIntent.NewOn(rows, "Taxes"))),
            newLabelAnswer(rows, NewLabel.Create("Taxes")),
        )
        assertEquals(NewLabelAnswer.Ready(set(add = listOf("kw:work"))), newLabelAnswer(rows, NewLabel.Existing("kw:work")))
        assertEquals(
            NewLabelAnswer.Refused(LabelNameProblem.Reserved),
            newLabelAnswer(rows, NewLabel.Refused(LabelNameProblem.Reserved)),
        )
        assertEquals(NewLabelAnswer.Unknown, newLabelAnswer(rows, null))
    }
}
