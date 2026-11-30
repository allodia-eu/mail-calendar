// The rule editor's text fields (docs/mail-rules.md rule 12): each edit is sent to the core as it is
// made, and the field keeps what is typed, caret included, taking the record's text only when the
// core moved it to something the field does not hold (FieldText, ControlComponentsFields.kt).
package eu.allodia.mailcal

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import uniffi.mailcal_bindings.RuleValueRefusal

/**
 * Which field "Add value" or "Add address" made, so focus and the keyboard go to it: the press
 * says how many fields stood, and the record holding more is the one that brought the new field.
 */
internal class NewFieldFocus {
    private var awaiting: Int? = null

    /** "Add" was pressed while [count] fields stood. */
    fun added(count: Int) {
        awaiting = count
    }

    /** The record now holds [count] fields: whether the last of them is the one to focus. */
    fun arrived(count: Int): Boolean {
        val before = awaiting ?: return false
        if (count <= before) return false
        awaiting = null
        return true
    }
}

/**
 * A field of the editor, saying its refusal beneath it. [onChange] is told each edit's text.
 *
 * While it has focus, the field and its refusal are kept in view together: the text field's own
 * scrolling stops at its text, so the line under it would sit behind the keyboard. It is asked
 * again as the keyboard moves and as the refusal comes and goes.
 */
@Composable
internal fun RuleTextField(
    text: String,
    label: String,
    refusal: RuleValueRefusal?,
    enabled: Boolean,
    tag: String,
    modifier: Modifier = Modifier,
    keyboard: KeyboardType = KeyboardType.Text,
    placeholder: String? = null,
    onChange: (String) -> Unit,
) {
    val ctx = LocalContext.current
    val field = remember { FieldText(text) }
    field.follow(text)
    val whole = remember { BringIntoViewRequester() }
    var focused by remember { mutableStateOf(false) }
    val keyboardTop = WindowInsets.ime.getBottom(LocalDensity.current)
    LaunchedEffect(focused, refusal, keyboardTop) {
        if (focused) {
            // After the frame that lays out what changed, so the whole field is measured.
            withFrameNanos { }
            whole.bringIntoView()
        }
    }
    OutlinedTextField(
        value = field.value,
        onValueChange = { if (field.type(it)) onChange(it.text) },
        enabled = enabled,
        singleLine = true,
        label = { Text(label) },
        placeholder = placeholder?.let { { Text(it) } },
        isError = refusal != null,
        supportingText = refusal?.let { { Text(RulesWords.refusal(ctx, it)) } },
        keyboardOptions = KeyboardOptions(keyboardType = keyboard, imeAction = ImeAction.Next),
        modifier = modifier
            .fillMaxWidth()
            .bringIntoViewRequester(whole)
            .onFocusChanged { focused = it.isFocused }
            .testTag(tag),
    )
}
