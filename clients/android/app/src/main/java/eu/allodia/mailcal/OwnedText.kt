// A text field's text kept by its owner as a String, while the field itself draws a TextFieldState.
package eu.allodia.mailcal

import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow

/**
 * The state a text field draws, for text its owner keeps as a String. Pass [state] and [edits] to
 * the field.
 */
internal class OwnedText(val state: TextFieldState, private val onEdit: (String) -> Unit) {
    // What the owner was last told the field shows, or last gave it: a change to anything else is
    // the user's.
    private var known = state.text.toString()

    /**
     * Hands what the user types to the owner in the same step that shows it. Mirroring the state
     * afterwards would reach the owner a frame late, and a rewrite the owner made in between would
     * drop what was typed meanwhile.
     */
    val edits = InputTransformation { follow(asCharSequence().toString()) }

    /** Hands [shown] to the owner unless it already knows it. */
    fun follow(shown: String) {
        if (shown == known) return
        known = shown
        onEdit(shown)
    }

    /** Shows the owner's [text], caret at the end, without handing it back. */
    fun rewrite(text: String) {
        known = text
        state.setTextAndPlaceCursorAtEnd(text)
    }
}

/**
 * [OwnedText] for [text]. When [text] and what the field shows stop [matching][matches], the owner
 * rewrote it (a suggestion accepted, a saved form emptied): the field takes [text].
 *
 * The state is not saved with the screen: the owner's [text] is the only copy, so a password typed
 * here goes no further than its owner lets it.
 */
@Composable
internal fun rememberOwnedText(
    text: String,
    onEdit: (String) -> Unit,
    matches: (shown: String, owned: String) -> Boolean = { shown, owned -> shown == owned },
): OwnedText {
    val edit by rememberUpdatedState(onEdit)
    val owned = remember { OwnedText(TextFieldState(text)) { edit(it) } }
    SideEffect {
        if (!matches(owned.state.text.toString(), text)) owned.rewrite(text)
    }
    // A change that does not pass through `edits`: the field's own undo and redo.
    LaunchedEffect(owned) {
        snapshotFlow { owned.state.text.toString() }.collect(owned::follow)
    }
    return owned
}
