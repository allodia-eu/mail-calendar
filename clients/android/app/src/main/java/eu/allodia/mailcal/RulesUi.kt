// What Settings → Rules draws and what it asks of the core (docs/mail-rules.md). The page and the
// editor are the core's records, read again on the RULES and SETTINGS signals; nothing here is a
// copy the client keeps of its own, and no rule about a rule is decided here.
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.focus.FocusRequester
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.RuleActionRow
import uniffi.mailcal_bindings.RuleActionSummary
import uniffi.mailcal_bindings.RuleConditionRow
import uniffi.mailcal_bindings.RuleConditionSummary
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
) {
    fun change(change: RuleEditorChange) = onIntent(RulesIntent.Change(change))
}

/**
 * Where a fact the core is about to state plugs in. Each answers from what the record carries today
 * and never from a kind, so the client restates no rule meanwhile.
 */
internal object RulesCoreSeams {
    // SEAM(core): the summary's own `takesFolder`.
    fun summaryNamesFolder(action: RuleActionSummary): Boolean = action.folder != null || action.folderPath != null

    // SEAM(core): the row's own `takesFolder`.
    fun rowTakesFolder(row: RuleActionRow): Boolean = row.folder != null || row.needsFolder

    // SEAM(core): the row's own `folderPath`, the folder a rule names that the account does not list.
    @Suppress("UNUSED_PARAMETER")
    fun rowFolderPath(row: RuleActionRow): String? = null

    // SEAM(core): the condition's numeric `sizeKb` beside a size value, said in the catalog's KB.
    @Suppress("UNUSED_PARAMETER")
    fun sizeKb(condition: RuleConditionSummary, value: String): Int? = null

    // SEAM(core): the page's own state for "no account is used for mail".
    fun noMailAccount(page: RulesPage): Boolean = page.accounts.isEmpty()

    // SEAM(core): the row's own `canAddAddress`. Not offered until the record says so.
    @Suppress("UNUSED_PARAMETER")
    fun canAddAddress(row: RuleActionRow): Boolean = false

    // SEAM(core): the condition row's own size flag: its values are a size in KB, entered as a
    // number.
    @Suppress("UNUSED_PARAMETER")
    fun rowIsSize(row: RuleConditionRow): Boolean = false

    // SEAM(core): the editor's own `addCondition`, `addException` and `addAction`. Until then each
    // is the editor's fields, and an exception only where the account keeps exceptions at all.
    fun addCondition(editor: RuleEditor): ControlState? = editor.fields

    fun addException(editor: RuleEditor): ControlState? = editor.fields.takeIf { editor.exceptions != null }

    fun addAction(editor: RuleEditor): ControlState? = editor.fields

    // SEAM(core): the record that says whether the page says an outcome the editor already said.
    @Suppress("UNUSED_PARAMETER")
    fun pageSaysOutcome(page: RulesPage, editor: RuleEditor?): Boolean = editor == null
}

/**
 * Where focus goes back to when the editor closes: the Edit button of the rule it was opened on, or
 * New rule. Each such control asks for its requester by its tag; [opened] marks the one pressed, and
 * [closed] hands focus back to it once.
 */
internal class RulesFocusReturn {
    private val requesters = mutableMapOf<String, FocusRequester>()
    private var pending: String? = null

    fun requester(tag: String): FocusRequester = requesters.getOrPut(tag) { FocusRequester() }

    fun opened(tag: String) {
        pending = tag
    }

    /** Gives focus back to the control the editor was opened from, if it is still on the page. */
    fun closed() {
        val tag = pending ?: return
        pending = null
        // A control that left the page (a rule deleted elsewhere) has no node to focus.
        runCatching { requesters[tag]?.requestFocus() }
    }
}
