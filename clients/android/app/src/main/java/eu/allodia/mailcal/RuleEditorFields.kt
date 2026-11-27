// The rule editor's text fields (docs/mail-rules.md rule 12): each edit is sent to the core as it is
// made, and the field keeps what is typed, caret included, taking the record's text only when the
// core moved it to something the field does not hold.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import uniffi.mailcal_bindings.RuleValueRefusal

/**
 * One field's text as typed, following the editor's record.
 *
 * A keystroke is sent at once, so the core's text is what was typed by the next read; but the
 * record on screen until that read is the one before it. So the field takes the record's text only
 * when the record moved since it was last drawn and holds something the field does not: a redraw
 * that brings back what was typed leaves the caret where it is.
 */
internal class RuleFieldText(initial: String) {
    var value by mutableStateOf(TextFieldValue(initial, TextRange(initial.length)))
        private set
    private var drawn = initial

    /** Follows the record's [text]. */
    fun follow(text: String) {
        if (text == drawn) return
        drawn = text
        if (text != value.text) value = TextFieldValue(text, TextRange(text.length))
    }

    /** The person typed [next]; whether its text differs from what the field held, and so is sent. */
    fun type(next: TextFieldValue): Boolean {
        val changed = next.text != value.text
        value = next
        return changed
    }
}

/** A field of the editor, saying its refusal beneath it. [onChange] is told each edit's text. */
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
    val field = remember { RuleFieldText(text) }
    field.follow(text)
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
        modifier = modifier.fillMaxWidth().testTag(tag),
    )
}

/** What a remove button says it removes: "Remove: Condition 2", or one value of it by place. */
internal fun ruleRemoveLabel(ctx: Context, part: String, value: Pair<String, Int>? = null): String {
    val what = value?.let { (field, index) -> "$part, $field ${index + 1}" } ?: part
    return "${L10n.rules_remove(ctx)}: $what"
}
