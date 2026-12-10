// What Settings → Rules draws and what it asks of the core (docs/mail-rules.md). The page and the
// editor are the core's records, read again on the RULES and SETTINGS signals; nothing here is a
// copy the client keeps of its own, and no rule about a rule is decided here.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.foundation.relocation.BringIntoViewRequester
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
    // How long a held control keeps its usual look (docs/waiting.md rule 8): the core's
    // `heldLookAfterMs()`, read by the activity; null draws a held control held at once.
    val heldLookAfterMs: Long? = null,
) {
    fun change(change: RuleEditorChange) = onIntent(RulesIntent.Change(change))
}

/**
 * Where focus goes back to when the editor closes: the row the page names (`focusAfterEditor`, by
 * the row's `key`, which survives the read that follows a save), scrolled into view, else New rule.
 * Each row asks for its requesters; keys no longer listed are forgotten as each listing is drawn.
 */
internal class RulesFocusReturn {
    /** What focus goes to, and what is scrolled into view first where it is a row. */
    class Target(val focus: FocusRequester, val view: BringIntoViewRequester?)

    private val edits = mutableMapOf<String, FocusRequester>()
    private val views = mutableMapOf<String, BringIntoViewRequester>()
    val newRule = FocusRequester()
    private var open = false

    /** The editor has closed and the page has not yet said where focus goes. */
    private var deciding = false

    /** The Edit button's requester of the row keyed [key]. */
    fun row(key: String): FocusRequester = edits.getOrPut(key) { FocusRequester() }

    /** The requester that scrolls the row keyed [key] into view. */
    fun view(key: String): BringIntoViewRequester = views.getOrPut(key) { BringIntoViewRequester() }

    /** Forgets every row not in [keys], the listing now drawn. */
    fun retain(keys: Collection<String>) {
        val listed = keys.toSet()
        edits.keys.retainAll(listed)
        views.keys.retainAll(listed)
    }

    /** How many rows have a requester: what a listing keeps, never more. */
    val held: Int get() = (edits.keys + views.keys).size

    /**
     * Follows whether the editor is open; once it has closed and the page says where focus goes
     * ([pending] clear), the row [target] names (by its key) or, for null or a row no longer
     * listed, New rule; else nothing. While [pending] holds, the rules the editor saved are not
     * listed yet and neither is chosen.
     */
    fun follow(editorOpen: Boolean, pending: Boolean, target: String?): Target? {
        if (open && !editorOpen) deciding = true
        open = editorOpen
        if (!deciding || editorOpen || pending) return null
        deciding = false
        val view = target?.let { views[it] } ?: return Target(newRule, null)
        return Target(edits[target] ?: newRule, view)
    }
}
