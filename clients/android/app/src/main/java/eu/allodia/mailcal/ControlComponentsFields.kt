// The fields of a form the core holds, beside ControlComponents.kt and part of the same set: a text
// field that sends each edit as it is made, and a day picker. Each is held while its ControlState
// is, keeping its usual look until the held look is due (docs/waiting.md rule 8), and draws no
// spinner: the spinner is the form's button's.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.ControlState

/**
 * One field's text as typed, following the core's record.
 *
 * A keystroke is sent at once, but a record read before the core had it can still be drawn: one
 * holding a text the field sent on its way to what it holds now. So the field remembers the texts
 * it sent and has not yet seen come back, and a record holding one of them is the core catching up,
 * never a reason to move the field. Only a record that moved to a text the field never sent (a
 * row's kind changed, another account chosen, Discard) is drawn over what is typed. Either way the
 * caret stays where it is unless the text is replaced.
 */
internal class FieldText(initial: String) {
    var value by mutableStateOf(TextFieldValue(initial, TextRange(initial.length)))
        private set
    private var drawn = initial
    private val sent = ArrayDeque<String>()

    /** Follows the record's [text]. */
    fun follow(text: String) {
        if (text == drawn) {
            // The record and the field agree: nothing still on its way can be the core catching up.
            if (text == value.text) sent.clear()
            return
        }
        drawn = text
        val seen = sent.indexOf(text)
        if (seen >= 0) {
            // Everything sent before it has been overtaken; what came after is still on its way.
            repeat(seen + 1) { sent.removeFirst() }
            return
        }
        sent.clear()
        if (text != value.text) value = TextFieldValue(text, TextRange(text.length))
    }

    /** The person typed [next]; whether its text differs from what the field held, and so is sent. */
    fun type(next: TextFieldValue): Boolean {
        val changed = next.text != value.text
        value = next
        if (changed) sent.addLast(next.text)
        return changed
    }
}

/**
 * A text field whose every edit is sent as it is made ([onChange]), following the record's [text]
 * as [FieldText] does. Held while [control] is: it takes no typing then, and keeps its usual look
 * until the held look is due. More than one line makes room for a paragraph, Return starting a new
 * line. [supporting] is said beneath it, as an error where [isError].
 */
@Composable
internal fun ControlLiveTextField(
    text: String,
    label: String,
    control: ControlState,
    tag: String,
    minLines: Int = 1,
    supporting: String? = null,
    isError: Boolean = false,
    onChange: (String) -> Unit,
) {
    val field = remember { FieldText(text) }
    field.follow(text)
    OutlinedTextField(
        value = field.value,
        onValueChange = { if (control.enabled && field.type(it)) onChange(it.text) },
        enabled = looksEnabled(control),
        readOnly = !control.enabled,
        singleLine = minLines == 1,
        minLines = minLines,
        label = { Text(label) },
        isError = isError,
        supportingText = supporting?.let { { Text(it) } },
        keyboardOptions = KeyboardOptions(imeAction = if (minLines == 1) ImeAction.Next else ImeAction.Default),
        modifier = Modifier.fillMaxWidth().testTag(tag),
    )
}

/**
 * A day under its [title], drawn as [shown] says it (the day with any time, or what no day means),
 * which opens the date picker on [day]. Done sends the day picked, `YYYY-MM-DD`, where it differs
 * from [day]; [clear], where given while a day is set, sends none. Held while [control] is: the
 * picker does not open then.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ControlDayPicker(
    title: String,
    day: String?,
    shown: String,
    clear: String?,
    control: ControlState,
    tag: String,
    onPick: (String?) -> Unit,
) {
    val ctx = LocalContext.current
    var picking by remember { mutableStateOf(false) }
    // A hold closes the picker, and it stays closed once the hold ends.
    LaunchedEffect(control.enabled) { if (!control.enabled) picking = false }
    Column(modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Text(title, style = MaterialTheme.typography.labelLarge)
        TextButton(
            onClick = { if (control.enabled) picking = true },
            enabled = looksEnabled(control),
            // Said with its title: the value alone does not say which day it is.
            modifier = Modifier.semantics { contentDescription = "$title, $shown" }.testTag(tag),
        ) {
            Icon(
                painter = painterResource(R.drawable.ic_calendar_month),
                contentDescription = null,
                modifier = Modifier.padding(end = 8.dp),
            )
            Text(shown)
        }
    }
    if (!picking) return
    val state = rememberDatePickerState(initialSelectedDateMillis = day?.let { dayMillis(it) })
    DatePickerDialog(
        onDismissRequest = { picking = false },
        confirmButton = {
            TextButton(
                onClick = {
                    picking = false
                    pickedDay(state.selectedDateMillis, day)?.let { onPick(it) }
                },
                modifier = Modifier.testTag("$tag-done"),
            ) { Text(L10n.action_done(ctx)) }
        },
        dismissButton = {
            Row {
                if (clear != null && day != null) {
                    TextButton(
                        onClick = {
                            picking = false
                            onPick(null)
                        },
                        modifier = Modifier.testTag("$tag-clear"),
                    ) { Text(clear) }
                }
                TextButton(onClick = { picking = false }, modifier = Modifier.testTag("$tag-cancel")) {
                    Text(L10n.action_cancel(ctx))
                }
            }
        },
    ) { DatePicker(state = state, modifier = Modifier.testTag("$tag-picker")) }
}

/** The day to send for what the picker holds ([millis]), or null where it holds none or [day] itself. */
internal fun pickedDay(millis: Long?, day: String?): String? = millis?.let { millisDay(it) }?.takeIf { it != day }
