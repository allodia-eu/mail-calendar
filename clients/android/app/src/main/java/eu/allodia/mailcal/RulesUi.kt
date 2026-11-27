// What Settings → Rules draws and what it asks of the core (docs/mail-rules.md). The page and the
// editor are the core's records, read again on the RULES and SETTINGS signals; nothing here is a
// copy the client keeps of its own, and no rule about a rule is decided here.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.focus.FocusRequester
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RulesIntent
import uniffi.mailcal_bindings.RulesPage

/** The page and the editor as last read, held by the activity. */
internal class RulesState {
    var page by mutableStateOf<RulesPage?>(null)

    // The editor while the core holds one open, else null.
    var editor by mutableStateOf<RuleEditor?>(null)
}

/** Settings → Rules' records and the calls its screens make. */
internal class RulesUi(
    val page: RulesPage?,
    val editor: RuleEditor?,
    // Every intent returns at once; the RULES signal draws what it came to.
    val onIntent: (RulesIntent) -> Unit,
    // The page came on screen: the core asks every account again and reads the selected one's rules.
    val onOpened: () -> Unit = {},
    // The page was left, or Settings closed: nothing is asked until it opens again.
    val onClosed: () -> Unit = {},
    // The page's Sign in again remedy for this account: the account page's own browser sign-in.
    val onSignInAgain: (account: String) -> Unit = {},
) {
    fun change(change: RuleEditorChange) = onIntent(RulesIntent.Change(change))
}

/**
 * Where focus goes back to when the editor closes: the row the page names (`focusAfterEditor`, by
 * the row's `key`, which survives the read that follows a save), else New rule. Each such control
 * asks for its requester; keys no longer listed are forgotten as each listing is drawn.
 */
internal class RulesFocusReturn {
    private val rows = mutableMapOf<String, FocusRequester>()
    val newRule = FocusRequester()
    private var open = false

    /** The Edit button's requester of the row keyed [key]. */
    fun row(key: String): FocusRequester = rows.getOrPut(key) { FocusRequester() }

    /** Forgets every row not in [keys], the listing now drawn. */
    fun retain(keys: Collection<String>) {
        rows.keys.retainAll(keys.toSet())
    }

    /** How many rows have a requester: what a listing keeps, never more. */
    val held: Int get() = rows.size

    /**
     * Follows whether the editor is open; when it has just closed, the control [target] names (a
     * row's key, or null for New rule) is the one to focus, else nothing.
     */
    fun follow(editorOpen: Boolean, target: String?): FocusRequester? {
        val closed = open && !editorOpen
        open = editorOpen
        if (!closed) return null
        return target?.let { rows[it] } ?: newRule
    }
}
