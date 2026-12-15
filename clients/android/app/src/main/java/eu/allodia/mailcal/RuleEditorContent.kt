// The rule editor's fields (docs/mail-rules.md rules 12 to 19), in the order a person reads them:
// the rule as a sentence (`preview`, worded as a page row's summary), the name and the switch where
// the record carries them, then When, Except when and Then, each under its glyph, and what most
// people never need under "More options". Every edit is one `RuleEditorChange`.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleConditionList
import uniffi.mailcal_bindings.RuleConditionRow
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RulePart

/** A kind picker's list: the common kinds first, then the expert ones after "More options". */
internal class KindMenu<T>(val kinds: List<T>, val moreFrom: Int?)

/** Orders [kinds] for a picker, the ones in [expert] last, in the order the record gives both. */
internal fun <T> kindMenu(kinds: List<T>, expert: List<T>): KindMenu<T> {
    val common = kinds.filter { it !in expert }
    val more = kinds.filter { it in expert }
    return KindMenu(common + more, common.size.takeIf { more.isNotEmpty() })
}

/** The editor's fields and rows, in the order the page reads them. */
@Composable
internal fun RuleEditorContent(editor: RuleEditor, ui: RulesUi) {
    val ctx = LocalContext.current
    val fields = editor.fields.copy(running = false)
    val send = ui::change
    RulePreview(editor)
    // Said here and never on the page too (docs/mail-rules.md rule 21); a transient one, as on the
    // page, takes no line.
    val lasting = editor.outcome?.takeIf { !it.transient }?.let { RulesWords.said(ctx, it) }
    OutcomeAnnouncer(lasting, "$RULE_EDITOR_TAG-announcer")
    lasting?.let { OutcomeText(it, "$RULE_EDITOR_TAG-outcome") }
    editor.readFailure?.let { failure ->
        Column(modifier = Modifier.padding(vertical = 4.dp).testTag("$RULE_EDITOR_TAG-read-failed")) {
            RuleRowError(L10n.rules_editor_read_failed(ctx), "$RULE_EDITOR_TAG-read-failed-line")
            RuleRowError(RulesWords.failure(ctx, failure), "$RULE_EDITOR_TAG-read-failed-why")
        }
    }
    val whole = editor.problems.filter { rowOf(it.part) == null }
    if (whole.isNotEmpty()) {
        Column(modifier = Modifier.padding(vertical = 4.dp).testTag("$RULE_EDITOR_TAG-problems")) {
            Text(L10n.rules_problems_heading(ctx), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
            whole.forEachIndexed { index, loss -> RuleRowError(RulesWords.loss(ctx, loss), "$RULE_EDITOR_TAG-problem-$index") }
        }
    }
    HeldFields(fields) { enabled ->
        editor.name?.let { name ->
            RuleTextField(
                text = name,
                label = L10n.rules_name(ctx),
                refusal = editor.nameRefusal,
                enabled = enabled,
                tag = "$RULE_EDITOR_TAG-name",
                placeholder = L10n.rules_name_placeholder(ctx),
            ) { send(RuleEditorChange.SetName(it)) }
        }
    }
    editor.enabled?.let { on ->
        ControlSwitchRow(L10n.rules_enabled(ctx), null, on, fields, "$RULE_EDITOR_TAG-enabled") {
            send(RuleEditorChange.SetEnabled(it))
        }
    }

    // When, with how the conditions combine as the heading's choice where the record asks it.
    RuleSectionHeading(R.drawable.ic_mail, L10n.rules_conditions_heading(ctx), "$RULE_EDITOR_TAG-when") {
        editor.matchAny?.let { any ->
            ControlDropdown(
                title = null,
                labels = listOf(L10n.rules_match_all(ctx), L10n.rules_match_any(ctx)),
                selected = if (any) 1 else 0,
                control = fields,
                tag = "$RULE_EDITOR_TAG-mode",
            ) { send(RuleEditorChange.SetMatchAny(it == 1)) }
        }
    }
    if (editor.conditions.isEmpty()) SettingsNote(L10n.rules_no_conditions(ctx), "$RULE_EDITOR_TAG-no-conditions")
    ConditionRows(RuleConditionList.CONDITIONS, editor.conditions, editor, ui)
    editor.addCondition?.let { add ->
        ControlTextButton(L10n.rules_add_condition(ctx), add.copy(running = false), "$RULE_EDITOR_TAG-add-condition", icon = R.drawable.ic_add) {
            send(RuleEditorChange.AddCondition(RuleConditionList.CONDITIONS))
        }
    }

    // Except when: an empty list is its Add button alone; the section appears once it holds one.
    editor.exceptions?.takeIf { it.isNotEmpty() }?.let { exceptions ->
        RuleSectionHeading(R.drawable.ic_block, L10n.rules_exceptions_heading(ctx), "$RULE_EDITOR_TAG-except")
        ConditionRows(RuleConditionList.EXCEPTIONS, exceptions, editor, ui)
    }
    editor.addException?.let { add ->
        ControlTextButton(L10n.rules_add_exception(ctx), add.copy(running = false), "$RULE_EDITOR_TAG-add-exception", icon = R.drawable.ic_add) {
            send(RuleEditorChange.AddCondition(RuleConditionList.EXCEPTIONS))
        }
    }

    RuleSectionHeading(R.drawable.ic_arrow_forward, L10n.rules_actions_heading(ctx), "$RULE_EDITOR_TAG-then")
    editor.actions.forEachIndexed { index, row ->
        key(index) {
            // The label picker is not drawn here yet: Apply label is offered to no row, and a row
            // that already is one keeps its kind in its menu.
            val actions = kindMenu(
                editor.actionKinds.filter { it != RuleActionKind.APPLY_LABEL || row.kind == RuleActionKind.APPLY_LABEL },
                editor.expertActionKinds,
            )
            RuleActionRowView(
                index = index,
                row = row,
                menu = actions,
                folders = editor.folders,
                problems = editor.problems.filter { it.part == RulePart.Action(index.toUInt()) },
                fields = fields,
                send = send,
            )
        }
    }
    if (editor.noAction) RuleRowError(L10n.rules_no_action(ctx), "$RULE_EDITOR_TAG-no-action")
    editor.addAction?.let { add ->
        ControlTextButton(L10n.rules_add_action(ctx), add.copy(running = false), "$RULE_EDITOR_TAG-add-action", icon = R.drawable.ic_add) {
            send(RuleEditorChange.AddAction)
        }
    }

    editor.stop?.let { stop ->
        val switch = @Composable {
            ControlSwitchRow(L10n.rules_stop(ctx), null, stop, fields, "$RULE_EDITOR_TAG-stop") {
                send(RuleEditorChange.SetStop(it))
            }
        }
        Spacer(modifier = Modifier.height(8.dp))
        if (editor.stopExpert) MoreOptions(switch) else switch()
    }
}

/** The rule as it stands, in the words a page row's summary uses, above the fields. */
@Composable
private fun RulePreview(editor: RuleEditor) {
    val ctx = LocalContext.current
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer),
        modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp).testTag("$RULE_EDITOR_TAG-preview"),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            RulesWords.summary(ctx, editor.preview).forEach {
                Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSecondaryContainer)
            }
        }
    }
}

/** A collapsed "More options" section, opened by its own button. */
@Composable
private fun MoreOptions(content: @Composable () -> Unit) {
    val ctx = LocalContext.current
    var open by rememberSaveable { mutableStateOf(false) }
    TextButton(onClick = { open = !open }, modifier = Modifier.testTag("$RULE_EDITOR_TAG-more-options")) {
        Text(L10n.rules_more_options(ctx))
        Icon(
            painter = painterResource(if (open) R.drawable.ic_keyboard_arrow_up else R.drawable.ic_keyboard_arrow_down),
            contentDescription = null,
        )
    }
    if (open) content()
}

@Composable
private fun ConditionRows(list: RuleConditionList, rows: List<RuleConditionRow>, editor: RuleEditor, ui: RulesUi) {
    val kinds = if (list == RuleConditionList.CONDITIONS) editor.conditionKinds else editor.exceptionKinds
    val menu = kindMenu(kinds, editor.expertConditionKinds)
    rows.forEachIndexed { index, row ->
        val part = if (list == RuleConditionList.CONDITIONS) {
            RulePart.Condition(index.toUInt())
        } else {
            RulePart.Exception(index.toUInt())
        }
        key(index) {
            RuleConditionRowView(
                list = list,
                index = index,
                row = row,
                menu = menu,
                problems = editor.problems.filter { it.part == part },
                fields = editor.fields.copy(running = false),
                send = ui::change,
            )
        }
    }
}

/** The row a problem is said beside, or null for a part of the whole rule, said above the rows. */
private fun rowOf(part: RulePart): UInt? = when (part) {
    is RulePart.Condition -> part.index
    is RulePart.Exception -> part.index
    is RulePart.Action -> part.index
    RulePart.Rule, RulePart.Mode, RulePart.Stop, RulePart.Enabled, RulePart.Name, RulePart.Order -> null
}

/** A section's heading under its glyph, with the section's own choice at its end where it has one. */
@Composable
private fun RuleSectionHeading(icon: Int, text: String, tag: String, choice: @Composable () -> Unit = {}) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 4.dp).testTag(tag),
    ) {
        Icon(
            painter = painterResource(icon),
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
            modifier = Modifier.size(20.dp),
        )
        Spacer(modifier = Modifier.width(8.dp))
        Text(text, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f).semantics { heading() })
        choice()
    }
}
