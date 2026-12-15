// What the label picker holds and what pressing in it sends (docs/labels.md rules 24 to 27). The
// core says, for each label, whether the selection carries it and what a press does
// (`addsOnPress`); this applies a press to the picker already on screen, so the label shows its
// new state before the rows are read again, and works out nothing else.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.LabelPicker
import uniffi.mailcal_bindings.LabelState
import uniffi.mailcal_bindings.MessageLabelsIntent
import uniffi.mailcal_bindings.NewLabel
import uniffi.mailcal_bindings.PickerLabel
import uniffi.mailcal_bindings.SelectedRow

/** A label of the picker as it stands on screen. */
internal fun PickerLabel.pressed(): PickerLabel =
    // Adding puts it on every message, removing takes it off every one: either way the selection
    // agrees afterwards, and the next press does the opposite.
    copy(state = if (addsOnPress) LabelState.ON else LabelState.OFF, addsOnPress = !addsOnPress)

/** What pressing [label] sends for [rows]. */
internal fun pressIntent(rows: List<SelectedRow>, label: PickerLabel): Intent {
    val id = label.look.id
    return Intent.MessageLabels(
        if (label.addsOnPress) {
            MessageLabelsIntent.Set(rows, add = listOf(id), remove = emptyList())
        } else {
            MessageLabelsIntent.Set(rows, add = emptyList(), remove = listOf(id))
        },
    )
}

/** The picker over [rows], applying each press at once. */
internal class LabelPickerState(val account: String, labels: List<PickerLabel>, val rows: List<SelectedRow>) {
    var labels: List<PickerLabel> by mutableStateOf(labels)
        private set

    /** Presses the label at [index]: what it sends, and the picker drawn with its new state. */
    fun press(index: Int): Intent? {
        val label = labels.getOrNull(index) ?: return null
        labels = labels.toMutableList().also { it[index] = label.pressed() }
        return pressIntent(rows, label)
    }

    companion object {
        fun of(picker: LabelPicker, rows: List<SelectedRow>) = LabelPickerState(picker.account, picker.labels, rows)
    }
}

/** What a name typed into New label… comes to, from the core's answer. */
internal sealed interface NewLabelAnswer {
    /** The core has not answered (the account's labels are being drawn again): nothing to send yet. */
    data object Unknown : NewLabelAnswer

    /** Save is enabled and sends [intent]. */
    data class Ready(val intent: Intent) : NewLabelAnswer

    /** Save is held, and the line says why. */
    data class Refused(val problem: uniffi.mailcal_bindings.LabelNameProblem) : NewLabelAnswer
}

internal fun newLabelAnswer(rows: List<SelectedRow>, answer: NewLabel?): NewLabelAnswer = when (answer) {
    null -> NewLabelAnswer.Unknown
    is NewLabel.Create -> NewLabelAnswer.Ready(Intent.MessageLabels(MessageLabelsIntent.NewOn(rows, answer.name)))
    // A label of that name exists: it is applied instead of refused (rule 26).
    is NewLabel.Existing ->
        NewLabelAnswer.Ready(Intent.MessageLabels(MessageLabelsIntent.Set(rows, add = listOf(answer.id), remove = emptyList())))
    is NewLabel.Refused -> NewLabelAnswer.Refused(answer.problem)
}
