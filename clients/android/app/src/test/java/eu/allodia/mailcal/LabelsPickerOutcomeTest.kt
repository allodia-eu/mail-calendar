// What New label… in a picker came to is said once, and only that (docs/labels.md rule 26): the
// picker closes once the name is sent, so the activity says it when the page is read again.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.LabelChangeKind
import uniffi.mailcal_bindings.LabelsOutcome
import uniffi.mailcal_bindings.LabelsResult

@RunWith(RobolectricTestRunner::class)
class LabelsPickerOutcomeTest {
    private fun came(serial: ULong, fromPicker: Boolean, result: LabelsResult = LabelsResult.Queued) =
        labelsPage(outcome = LabelsOutcome(serial, LabelChangeKind.CREATE, result, transient = false, fromPicker = fromPicker))

    @Test
    fun the_first_read_says_nothing_and_a_later_picker_outcome_is_said_once() {
        val state = LabelsState()
        assertNull(state.pickerOutcome(came(4uL, fromPicker = true)))

        val next = came(5uL, fromPicker = true)
        assertEquals(next.outcome, state.pickerOutcome(next))
        assertNull(state.pickerOutcome(next))
    }

    @Test
    fun an_outcome_the_page_asked_for_is_not_the_pickers() {
        val state = LabelsState()
        assertNull(state.pickerOutcome(labelsPage()))

        assertNull(state.pickerOutcome(came(1uL, fromPicker = false, result = LabelsResult.Done)))
        val picker = came(2uL, fromPicker = true)
        assertEquals(picker.outcome, state.pickerOutcome(picker))
    }
}
