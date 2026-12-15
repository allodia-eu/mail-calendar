// What the label picker holds and what pressing in it sends (docs/labels.md rules 24 to 27). The
// core says, for each label, whether the selection carries it and what a press does
// (`addsOnPress`); a press sends that and the picker is asked again when the core publishes, so
// the state drawn is always the core's.
package eu.allodia.mailcal

import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.MessageLabelsIntent
import uniffi.mailcal_bindings.NewLabel
import uniffi.mailcal_bindings.PickerLabel
import uniffi.mailcal_bindings.SelectedRow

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
