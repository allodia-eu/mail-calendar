// The fields of a form the core holds, beside ControlComponents.kt and part of the same set: the
// text a field shows while edits it sent are on their way to the core.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue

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
        if (text == drawn) return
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
