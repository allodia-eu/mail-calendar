// The label picker (docs/labels.md rules 24 to 27): every label of the rows' account, each on, off
// or mixed for the selection, and New label… last. The core answers it (`label_picker`) from the
// store, so it is asked off the UI thread (docs/waiting.md); a press sends its intent at once and
// the label shows its new state. Opened from a row's menu, the selection bar and the reading
// overflow, wherever the core offers Labels.
package eu.allodia.mailcal

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TriStateCheckbox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.mailcal_bindings.Intent
import uniffi.mailcal_bindings.LabelPicker
import uniffi.mailcal_bindings.LabelState
import uniffi.mailcal_bindings.MailcalApp
import uniffi.mailcal_bindings.MessageLabelsIntent
import uniffi.mailcal_bindings.NewLabel
import uniffi.mailcal_bindings.SelectedRow

internal const val LABEL_PICKER_TAG = "label-picker"

/** What the picker reads from and sends to the core. */
internal class LabelsAccess(
    // Blocks on the store: ask it off the UI thread. Null where the rows span accounts or the
    // account keeps no labels.
    val picker: (List<SelectedRow>) -> LabelPicker?,
    // From the labels already held, so a UI thread may ask on each keystroke.
    val check: (account: String, name: String) -> NewLabel?,
    val send: (Intent) -> Unit,
) {
    /** A press on a label searches for it, within its own account (rule 29). */
    fun search(account: String, label: String) = send(Intent.MessageLabels(MessageLabelsIntent.Search(account, label)))

    companion object {
        /** No labels: a list drawn without a core, a test or a screenshot. */
        val NONE = LabelsAccess(picker = { null }, check = { _, _ -> null }, send = {})

        /** The core's picker, name check and intents. */
        fun of(app: MailcalApp) = LabelsAccess(
            picker = { rows -> app.labelPicker(rows) },
            check = { account, name -> app.checkNewLabel(account, name) },
            send = { app.dispatch(it) },
        )
    }
}

/** The picker over [rows], closed by [onClose]; closes at once where the core offers none. */
@Composable
internal fun LabelPickerDialog(rows: List<SelectedRow>, access: LabelsAccess, onClose: () -> Unit) {
    val ctx = LocalContext.current
    // Null while it is read; a result of `None` is a picker that is not offered.
    val read by produceState<Pair<Boolean, LabelPicker?>>(false to null, rows) {
        value = true to withContext(Dispatchers.IO) { access.picker(rows) }
    }
    val (done, picker) = read
    LaunchedEffect(done, picker) { if (done && picker == null) onClose() }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(L10n.labels_picker_title(ctx)) },
        text = {
            if (picker == null) {
                CircularProgressIndicator(modifier = Modifier.size(24.dp).testTag("$LABEL_PICKER_TAG-loading"))
            } else {
                LabelPickerBody(remember(picker) { LabelPickerState.of(picker, rows) }, access, onClose)
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onClose) { Text(L10n.action_done(ctx)) } },
    )
}

@Composable
private fun LabelPickerBody(state: LabelPickerState, access: LabelsAccess, onClose: () -> Unit) {
    val ctx = LocalContext.current
    var naming by rememberSaveable { mutableStateOf(false) }
    val labels = state.labels
    LazyColumn(modifier = Modifier.heightIn(max = 360.dp).testTag(LABEL_PICKER_TAG)) {
        itemsIndexed(labels, key = { _, label -> label.look.id }) { index, label ->
            val said = if (label.state == LabelState.MIXED) L10n.labels_mixed(ctx) else null
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Checkbox) {
                        state.press(index)?.let(access.send)
                    }
                    .semantics(mergeDescendants = true) {
                        said?.let { stateDescription = it }
                    }
                    .testTag("$LABEL_PICKER_TAG-$index"),
            ) {
                TriStateCheckbox(
                    state = label.state.toggleable(),
                    // The row takes the press; the box only shows the state.
                    onClick = null,
                    modifier = Modifier.padding(end = 12.dp),
                )
                LabelChip(label.look, "$LABEL_PICKER_TAG-chip-$index")
            }
        }
        item(key = "new") {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .clickable(role = Role.Button) { naming = true }
                    .testTag("$LABEL_PICKER_TAG-new"),
            ) {
                Icon(painter = painterResource(R.drawable.ic_add), contentDescription = null)
                Spacer(modifier = Modifier.width(12.dp))
                Text(L10n.labels_picker_new(ctx), style = MaterialTheme.typography.bodyLarge)
            }
        }
    }
    if (naming) NewLabelDialog(state, access, onDone = { naming = false; onClose() }, onCancel = { naming = false })
}

private fun LabelState.toggleable() = when (this) {
    LabelState.ON -> ToggleableState.On
    LabelState.OFF -> ToggleableState.Off
    LabelState.MIXED -> ToggleableState.Indeterminate
}

/** The name of a new label, checked on each keystroke by the core (rule 26). */
@Composable
private fun NewLabelDialog(state: LabelPickerState, access: LabelsAccess, onDone: () -> Unit, onCancel: () -> Unit) {
    val ctx = LocalContext.current
    var name by rememberSaveable { mutableStateOf("") }
    val answer = remember(name) { newLabelAnswer(state.rows, access.check(state.account, name)) }
    val problem = (answer as? NewLabelAnswer.Refused)?.problem
        // An empty field says nothing until something was typed: the held button is enough.
        ?.takeIf { name.isNotEmpty() }
        ?.let { LabelsWords.problem(ctx, it) }
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text(L10n.labels_picker_new(ctx)) },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text(L10n.labels_new_name(ctx)) },
                singleLine = true,
                isError = problem != null,
                supportingText = problem?.let { { Text(it) } },
                modifier = Modifier.fillMaxWidth().testTag("$LABEL_PICKER_TAG-name"),
            )
        },
        confirmButton = {
            TextButton(
                onClick = {
                    (answer as? NewLabelAnswer.Ready)?.let { access.send(it.intent) }
                    onDone()
                },
                enabled = answer is NewLabelAnswer.Ready,
                modifier = Modifier.testTag("$LABEL_PICKER_TAG-create"),
            ) { Text(L10n.labels_create(ctx)) }
        },
        dismissButton = { TextButton(onClick = onCancel) { Text(L10n.action_cancel(ctx)) } },
    )
}
