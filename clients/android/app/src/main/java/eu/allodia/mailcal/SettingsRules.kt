// Settings → Rules (docs/mail-rules.md), drawn from the core's `RulesPage`: the account picker, the
// selected account's state or its rules with exactly the controls each row offers, New rule, and
// what the last change came to. Every control is the record's, drawn through the control
// components (docs/waiting.md), and sends a `RulesIntent`; a control the record leaves out is not
// drawn. While the core holds an editor open it is drawn full screen over the page
// (RuleEditorDialog.kt).
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.RuleRow
import uniffi.mailcal_bindings.RulesIntent
import uniffi.mailcal_bindings.RulesListState
import uniffi.mailcal_bindings.RulesOutcome
import uniffi.mailcal_bindings.RulesPage
import uniffi.mailcal_bindings.RulesRemedy

internal const val RULES_TAG = "rules"

/** A row's tag, by its `key`, which stays the same across reads. */
internal fun ruleRowTag(key: String) = "$RULES_TAG-row-$key"

@Composable
internal fun RulesCategory(ui: RulesUi) {
    val ctx = LocalContext.current
    val opened by rememberUpdatedState(ui.onOpened)
    val closed by rememberUpdatedState(ui.onClosed)
    DisposableEffect(Unit) {
        opened()
        onDispose { closed() }
    }
    var deleting by remember { mutableStateOf<RuleRow?>(null) }
    val focus = remember { RulesFocusReturn() }
    val page = ui.page ?: return
    val editorOpen = ui.editor != null
    LaunchedEffect(editorOpen) {
        val target = focus.follow(editorOpen, page.focusAfterEditor) ?: return@LaunchedEffect
        // After the frame that lays the listing out, so a rule just added has a place to scroll to.
        withFrameNanos { }
        target.view?.bringIntoView()
        runCatching { target.focus.requestFocus() }
    }
    RulesOutcomeAnnouncer(page.outcome, "$RULES_TAG-announcer")
    if (page.state == RulesListState.NoAccounts) {
        RulesNote(L10n.rules_no_accounts(ctx), "$RULES_TAG-no-accounts")
        return
    }
    ControlDropdown(
        title = L10n.rules_account(ctx),
        labels = page.accounts.map { RulesWords.account(ctx, it) },
        selected = page.accounts.indexOfFirst { it.accountId == page.selected },
        control = page.picker,
        tag = "$RULES_TAG-account",
    ) { index -> page.accounts.getOrNull(index)?.let { ui.onIntent(RulesIntent.SelectAccount(it.accountId)) } }
    Spacer(modifier = Modifier.height(8.dp))
    page.outcome?.let { RulesOutcomeText(it, "$RULES_TAG-outcome") }
    when (val state = page.state) {
        RulesListState.NoAccounts -> Unit
        RulesListState.Loading -> Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(vertical = 8.dp).testTag("$RULES_TAG-loading"),
        ) {
            CircularProgressIndicator(modifier = Modifier.size(18.dp))
            Spacer(modifier = Modifier.width(8.dp))
            Text(L10n.rules_loading(ctx), style = MaterialTheme.typography.bodyMedium)
        }
        RulesListState.NotConnected -> RulesNote(L10n.rules_not_connected(ctx), "$RULES_TAG-not-connected")
        RulesListState.NotOffered -> RulesNote(L10n.rules_not_offered(ctx), "$RULES_TAG-not-offered")
        is RulesListState.Failed -> SettingsGroupCard(L10n.rules_read_failed(ctx), RulesWords.failure(ctx, state.failure)) {
            RulesFailedControls(page, ui)
        }
        RulesListState.Listed -> RulesList(page, ui, focus) { deleting = it }
    }
    ui.editor?.let { RuleEditorDialog(it, ui) }
    deleting?.let { rule ->
        ConfirmDialog(
            title = rule.name?.takeIf { it.isNotEmpty() }?.let { L10n.rules_delete_title_named(ctx, it) }
                ?: L10n.rules_delete_title(ctx),
            message = L10n.rules_delete_message(ctx),
            action = L10n.rules_delete_confirm(ctx),
            tag = "$RULES_TAG-delete",
        ) { yes ->
            deleting = null
            if (yes) ui.onIntent(RulesIntent.Delete(rule.id))
        }
    }
}

/** Try again, and the remedy the page offers beside it where Try again cannot help. */
@Composable
private fun RulesFailedControls(page: RulesPage, ui: RulesUi) {
    val ctx = LocalContext.current
    val account = page.selected
    if (page.remedy == RulesRemedy.SIGN_IN_AGAIN && account != null) {
        RulesNote(L10n.rules_sign_in_again_hint(ctx), "$RULES_TAG-sign-in-again-hint")
        // Opens the browser and starts nothing on this page: held with the page, never running.
        ControlButton(
            label = L10n.rules_sign_in_again(ctx),
            control = page.refresh.copy(running = false),
            tag = "$RULES_TAG-sign-in-again",
        ) { ui.onSignInAgain(account) }
        Spacer(modifier = Modifier.height(8.dp))
    }
    ControlButton(
        label = L10n.rules_try_again(ctx),
        control = page.refresh,
        tag = "$RULES_TAG-try-again",
        outlined = page.remedy != null,
    ) { ui.onIntent(RulesIntent.Refresh) }
}

/** The selected account's rules, in the server's order, with Refresh and New rule. */
@Composable
private fun RulesList(page: RulesPage, ui: RulesUi, focus: RulesFocusReturn, onDelete: (RuleRow) -> Unit) {
    val ctx = LocalContext.current
    focus.retain(page.rules.map { it.key })
    if (page.inactive) RulesNote(L10n.rules_inactive(ctx), "$RULES_TAG-inactive")
    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
        ControlTextButton(
            label = L10n.rules_refresh(ctx),
            control = page.refresh,
            tag = "$RULES_TAG-refresh",
        ) { ui.onIntent(RulesIntent.Refresh) }
    }
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
            if (page.rules.isEmpty()) RulesNote(L10n.rules_empty(ctx), "$RULES_TAG-empty")
            page.rules.forEachIndexed { index, rule ->
                key(rule.key) {
                    if (index > 0) HorizontalDivider()
                    RuleRowView(rule, ui, focus, onDelete)
                }
            }
        }
    }
    page.add?.let { add ->
        Spacer(modifier = Modifier.height(12.dp))
        ControlButton(
            label = L10n.rules_new(ctx),
            control = add,
            tag = "$RULES_TAG-new",
            modifier = Modifier.focusRequester(focus.newRule),
        ) { ui.onIntent(RulesIntent.New) }
    }
}

/** One rule: its name, whether it runs, what it does, what the server says of it, its controls. */
@Composable
private fun RuleRowView(rule: RuleRow, ui: RulesUi, focus: RulesFocusReturn, onDelete: (RuleRow) -> Unit) {
    val ctx = LocalContext.current
    val tag = ruleRowTag(rule.key)
    val name = rule.name?.takeIf { it.isNotEmpty() } ?: L10n.rules_unnamed(ctx)
    val off = L10n.rules_off(ctx).takeIf { !rule.enabled }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .bringIntoViewRequester(focus.view(rule.key))
            .padding(vertical = 8.dp)
            .testTag(tag),
    ) {
        val toggle = rule.toggle
        if (toggle != null) {
            ControlSwitchRow(title = name, note = off, on = rule.enabled, control = toggle, tag = "$tag-toggle") {
                ui.onIntent(RulesIntent.Toggle(rule.id))
            }
        } else {
            Text(name, style = MaterialTheme.typography.bodyLarge)
            off?.let { RulesNote(it, "$tag-off") }
        }
        rule.summary?.let { summary ->
            Column(modifier = Modifier.padding(top = 4.dp).testTag("$tag-summary")) {
                RulesWords.summary(ctx, summary).forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
            }
        }
        if (rule.madeElsewhere) RulesNote(L10n.rules_made_elsewhere(ctx), "$tag-made-elsewhere")
        if (rule.inError) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 4.dp).testTag("$tag-in-error")) {
                Icon(
                    painter = painterResource(R.drawable.ic_warning),
                    contentDescription = L10n.rules_in_error(ctx),
                    tint = MaterialTheme.colorScheme.error,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(6.dp))
                // Said once, through the glyph's description.
                Text(
                    L10n.rules_in_error(ctx),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.clearAndSetSemantics {},
                )
            }
        }
        if (rule.readOnly) RulesNote(L10n.rules_read_only(ctx), "$tag-read-only")
        RuleRowControls(rule, tag, ui, focus, onDelete)
    }
}

/** The row's controls, each only where the record offers it. */
@Composable
private fun RuleRowControls(rule: RuleRow, tag: String, ui: RulesUi, focus: RulesFocusReturn, onDelete: (RuleRow) -> Unit) {
    val ctx = LocalContext.current
    if (listOf(rule.edit, rule.moveUp, rule.moveDown, rule.delete).all { it == null }) return
    Row(verticalAlignment = Alignment.CenterVertically) {
        rule.edit?.let {
            ControlIconButton(
                R.drawable.ic_edit,
                L10n.rules_edit(ctx),
                it,
                "$tag-edit",
                modifier = Modifier.focusRequester(focus.row(rule.key)),
            ) { ui.onIntent(RulesIntent.Edit(rule.id)) }
        }
        rule.moveUp?.let {
            ControlIconButton(R.drawable.ic_arrow_upward, L10n.rules_move_up(ctx), it, "$tag-up") {
                ui.onIntent(RulesIntent.MoveUp(rule.id))
            }
        }
        rule.moveDown?.let {
            ControlIconButton(R.drawable.ic_arrow_downward, L10n.rules_move_down(ctx), it, "$tag-down") {
                ui.onIntent(RulesIntent.MoveDown(rule.id))
            }
        }
        Spacer(modifier = Modifier.weight(1f))
        rule.delete?.let {
            ControlIconButton(R.drawable.ic_delete, L10n.rules_delete(ctx), it, "$tag-delete", destructive = true) {
                onDelete(rule)
            }
        }
    }
}

/** What a change came to, a line each, drawn as an error where it did not go as asked. */
@Composable
internal fun RulesOutcomeText(outcome: RulesOutcome, tag: String) {
    val ctx = LocalContext.current
    val color = if (RulesWords.isFailure(outcome)) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant
    Column(modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag(tag)) {
        RulesWords.outcome(ctx, outcome).forEach { Text(it, style = MaterialTheme.typography.bodyMedium, color = color) }
    }
}

/**
 * Says each new outcome to assistive technology once, by its serial: a node that is always there,
 * a polite live region whose own description changes, as the notices' announcer does. The
 * description is emptied for a frame first, so the same words arriving again are said again. The
 * outcome standing when the node first draws was said before, and is not said again.
 */
@Composable
internal fun RulesOutcomeAnnouncer(outcome: RulesOutcome?, tag: String) {
    val ctx = LocalContext.current
    val serials = remember { OutcomeSerials(outcome?.serial) }
    var said by remember { mutableStateOf("") }
    LaunchedEffect(outcome?.serial) {
        if (outcome == null || !serials.fresh(outcome.serial)) return@LaunchedEffect
        said = ""
        withFrameNanos { }
        said = RulesWords.outcome(ctx, outcome).joinToString("\n")
    }
    // Read here, in composition, so a change draws the node again.
    val text = said
    Box(
        modifier = Modifier.size(1.dp).testTag(tag).semantics {
            liveRegion = LiveRegionMode.Polite
            if (text.isNotEmpty()) contentDescription = text
        },
    )
}

/** A plain line of explanation under or between controls. */
@Composable
internal fun RulesNote(text: String, tag: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(vertical = 4.dp).testTag(tag),
    )
}
