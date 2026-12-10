// The suggestion list's highlight: the one row Return adds (docs/contacts.md §4).
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.mailcal_bindings.RecipientMatch
import uniffi.mailcal_bindings.RecipientSuggestions

/**
 * What the list shows and which row is highlighted.
 *
 * The core says which row a fresh list starts on ([load]); the keys move it from there, and the
 * caret stays in the field throughout. Down from no row goes to the first, Up from the first goes
 * back to none, so the token is as typed. Escape closes the list until the next result arrives.
 */
internal class RecipientHighlight {
    var matches: List<RecipientMatch> by mutableStateOf(emptyList())
        private set

    /** The highlighted row, or `null` when none is. */
    var index: Int? by mutableStateOf(null)
        private set

    private var dismissed by mutableStateOf(false)

    /** The row Return adds, while the list is open. */
    val highlighted: RecipientMatch? get() = index?.let { matches.getOrNull(it) }

    // The token the matches answer; a Return for any other token must not take their highlight.
    private var loadedToken: String? = null

    // The token a Return is waiting on the answer for.
    private var pendingToken: String? = null

    /**
     * A result for [token]: the list starts on the row the core chose, and opens again after Escape.
     * Returns the outcome of a Return that was waiting for exactly this answer, else `null`.
     */
    fun load(token: String, result: RecipientSuggestions): EnterOutcome? {
        matches = result.matches
        index = result.highlighted?.toInt()?.takeIf { it in result.matches.indices }
        dismissed = false
        loadedToken = token
        if (pendingToken != token) return null
        pendingToken = null
        return decide(token)
    }

    fun clear() {
        matches = emptyList()
        index = null
        dismissed = false
        loadedToken = null
        pendingToken = null
    }

    /** The token changed: a further keystroke cancels a Return still waiting for the old one. */
    fun tokenChanged(token: String) {
        if (pendingToken != null && pendingToken != token) pendingToken = null
    }

    /**
     * Return, or the keyboard's Done, for [field]. With [lookups] and a token whose lookup has not
     * answered yet, the list on screen belongs to an earlier token, so the press waits for the
     * answer ([load] returns the outcome) instead of taking that list's highlight.
     */
    fun enter(field: String, lookups: Boolean): EnterOutcome {
        val token = currentRecipientToken(field)
        if (!lookups || token.isEmpty()) return EnterOutcome.FinishTyped
        if (loadedToken != token) {
            if (dismissed) return EnterOutcome.FinishTyped
            pendingToken = token
            return EnterOutcome.Wait
        }
        return decide(token)
    }

    private fun decide(token: String): EnterOutcome {
        val row = highlighted
        val open = !dismissed && shouldShowSuggestions(token, matches.map { it.email })
        return if (open && row != null) EnterOutcome.Accept(row) else EnterOutcome.FinishTyped
    }

    /** Whether the list is drawn for [field], which the keys act on only while it is. */
    fun isOpen(field: String, focused: Boolean): Boolean =
        focused && !dismissed && shouldShowSuggestions(field, matches.map { it.email })

    /** Down: `true` when the list took the key. The last row stays the last. */
    fun down(open: Boolean): Boolean {
        if (!open) return false
        index = stepDown(index, matches.size)
        return true
    }

    /** Up: `true` when the list took the key. */
    fun up(open: Boolean): Boolean {
        if (!open) return false
        index = stepUp(index)
        return true
    }

    /** Escape: `true` when it closed an open list. */
    fun escape(open: Boolean): Boolean {
        if (!open) return false
        dismissed = true
        return true
    }

    /** The pointer is over [row]: the same highlight, so keyboard and pointer never disagree. */
    fun hover(row: Int) {
        if (row in matches.indices) index = row
    }
}

internal fun stepDown(current: Int?, count: Int): Int? = when {
    count <= 0 -> null
    current == null -> 0
    else -> (current + 1).coerceAtMost(count - 1)
}

internal fun stepUp(current: Int?): Int? = when {
    current == null || current <= 0 -> null
    else -> current - 1
}

/** What a Return does: add a suggestion, finish the typed text, or wait for the lookup. */
internal sealed interface EnterOutcome {
    data class Accept(val match: RecipientMatch) : EnterOutcome

    data object FinishTyped : EnterOutcome

    data object Wait : EnterOutcome
}
