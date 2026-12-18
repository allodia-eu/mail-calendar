// What Settings → Labels draws and asks of the core (docs/labels.md rules 13 to 20). The page is
// the core's record, read again on the LABELS and SETTINGS signals; nothing here is a copy the
// client keeps of its own, and no rule about a label or a name is decided here.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.mailcal_bindings.LabelNameCheck
import uniffi.mailcal_bindings.LabelsIntent
import uniffi.mailcal_bindings.LabelsOutcome
import uniffi.mailcal_bindings.LabelsPage

/** The page as last read, held by the activity. */
internal class LabelsState {
    var page by mutableStateOf<LabelsPage?>(null)

    // Counts what the core published that moves what a label picker shows: the page, the labels
    // on rows (the mailbox list). A picker open on screen asks again when it moves.
    var signals by mutableIntStateOf(0)

    // The serial of the last outcome New label… in a picker led to that was said; null until the
    // page is first read.
    private var pickerSaid: ULong? = null

    /**
     * What New label… in a picker came to, to say once (docs/labels.md rule 26): the newest outcome
     * the picker asked for, past the last one said. The first read only notes where it stands.
     */
    fun pickerOutcome(page: LabelsPage?): LabelsOutcome? {
        val outcome = page?.outcome
        val said = pickerSaid
        if (said == null) {
            pickerSaid = outcome?.serial ?: 0uL
            return null
        }
        if (outcome == null || !outcome.fromPicker || outcome.serial <= said) return null
        pickerSaid = outcome.serial
        return outcome
    }
}

/** Settings → Labels' record and the calls its screens make. */
internal class LabelsUi(
    val page: LabelsPage?,
    // Every intent returns at once; the LABELS signal draws what it came to.
    val onIntent: (LabelsIntent) -> Unit,
    // Whether a name may be given to a new label (renaming null) or to the label `renaming` names,
    // asked on each keystroke from the core's memory.
    val nameCheck: (account: String, name: String, renaming: String?) -> LabelNameCheck =
        { _, _, _ -> LabelNameCheck.Valid },
    // The page came on screen: every account is asked again and the selected one's labels read.
    val onOpened: () -> Unit = {},
    // The page was left, or Settings closed: nothing is asked until it opens again.
    val onClosed: () -> Unit = {},
    // How long a held control keeps its usual look (docs/waiting.md rule 8): the core's
    // `heldLookAfterMs()`, read by the activity; null draws a held control held at once.
    val heldLookAfterMs: Long? = null,
)
