// The rule editor (docs/mail-rules.md rules 12 to 21), drawn from the core's `RuleEditor` while it
// holds one open: name, on, how the conditions combine, the conditions, the exceptions, the actions
// and stop, each only where the record carries it, with each refusal beside its field and what the
// account would not keep. Every edit is one `RuleEditorChange`; Save and Cancel are the record's
// controls. Nothing about the rule is kept here.
//
// A full-screen Dialog, as the signature editor is: a rule's rows do not fit a phone-sized alert.
// The system back button reaches onDismissRequest, so back cancels exactly as the close button does.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import uniffi.mailcal_bindings.RuleConditionList
import uniffi.mailcal_bindings.RuleConditionRow
import uniffi.mailcal_bindings.RuleEditor
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RulePart
import uniffi.mailcal_bindings.RulesIntent

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun RuleEditorDialog(editor: RuleEditor, ui: RulesUi) {
    val ctx = LocalContext.current
    val cancel = { if (editor.cancel.enabled) ui.onIntent(RulesIntent.Cancel) }
    Dialog(
        onDismissRequest = cancel,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        SystemBarsMatchTheme()
        Surface(modifier = Modifier.fillMaxSize().testTag(RULE_EDITOR_TAG)) {
            Scaffold(
                modifier = Modifier.imePadding(),
                topBar = {
                    TopAppBar(
                        title = {
                            Text(if (editor.isNew) L10n.rules_editor_new_title(ctx) else L10n.rules_editor_edit_title(ctx))
                        },
                        navigationIcon = {
                            ControlIconButton(
                                icon = R.drawable.ic_close,
                                label = L10n.rules_cancel(ctx),
                                control = editor.cancel,
                                tag = "$RULE_EDITOR_TAG-cancel",
                                iconSize = 24.dp,
                            ) { ui.onIntent(RulesIntent.Cancel) }
                        },
                        actions = {
                            ControlIconButton(
                                icon = R.drawable.ic_check,
                                label = L10n.rules_save(ctx),
                                control = editor.save,
                                tag = "$RULE_EDITOR_TAG-save",
                                iconSize = 24.dp,
                            ) { ui.onIntent(RulesIntent.Save) }
                        },
                    )
                },
            ) { padding ->
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(padding)
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 16.dp),
                ) {
                    RuleEditorContent(editor, ui)
                    Spacer(modifier = Modifier.height(24.dp))
                }
            }
        }
    }
}

/** The editor's fields and rows, in the order the page reads them. */
@Composable
internal fun RuleEditorContent(editor: RuleEditor, ui: RulesUi) {
    val ctx = LocalContext.current
    val fields = editor.fields.copy(running = false)
    val send = ui::change
    // Said here and never on the page too (docs/mail-rules.md rule 21).
    RulesOutcomeAnnouncer(editor.outcome, "$RULE_EDITOR_TAG-announcer")
    editor.outcome?.let { RulesOutcomeText(it, "$RULE_EDITOR_TAG-outcome") }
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

    RuleEditorHeading(L10n.rules_conditions_heading(ctx))
    editor.matchAny?.let { any ->
        ControlDropdown(
            title = L10n.rules_part_mode(ctx),
            labels = listOf(L10n.rules_match_all(ctx), L10n.rules_match_any(ctx)),
            selected = if (any) 1 else 0,
            control = fields,
            tag = "$RULE_EDITOR_TAG-mode",
        ) { send(RuleEditorChange.SetMatchAny(it == 1)) }
    }
    if (editor.conditions.isEmpty()) RulesNote(L10n.rules_no_conditions(ctx), "$RULE_EDITOR_TAG-no-conditions")
    ConditionRows(RuleConditionList.CONDITIONS, editor.conditions, editor, ui)
    editor.addCondition?.let { add ->
        ControlTextButton(L10n.rules_add_condition(ctx), add.copy(running = false), "$RULE_EDITOR_TAG-add-condition", icon = R.drawable.ic_add) {
            send(RuleEditorChange.AddCondition(RuleConditionList.CONDITIONS))
        }
    }

    editor.exceptions?.let { exceptions ->
        RuleEditorHeading(L10n.rules_exceptions_heading(ctx))
        ConditionRows(RuleConditionList.EXCEPTIONS, exceptions, editor, ui)
    }
    editor.addException?.let { add ->
        ControlTextButton(L10n.rules_add_exception(ctx), add.copy(running = false), "$RULE_EDITOR_TAG-add-exception", icon = R.drawable.ic_add) {
            send(RuleEditorChange.AddCondition(RuleConditionList.EXCEPTIONS))
        }
    }

    RuleEditorHeading(L10n.rules_actions_heading(ctx))
    editor.actions.forEachIndexed { index, row ->
        key(index) {
            RuleActionRowView(
                index = index,
                row = row,
                kinds = editor.actionKinds,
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
        Spacer(modifier = Modifier.height(8.dp))
        ControlSwitchRow(L10n.rules_stop(ctx), null, stop, fields, "$RULE_EDITOR_TAG-stop") {
            send(RuleEditorChange.SetStop(it))
        }
    }
}

@Composable
private fun ConditionRows(list: RuleConditionList, rows: List<RuleConditionRow>, editor: RuleEditor, ui: RulesUi) {
    val kinds = if (list == RuleConditionList.CONDITIONS) editor.conditionKinds else editor.exceptionKinds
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
                kinds = kinds,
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

@Composable
private fun RuleEditorHeading(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.titleMedium,
        modifier = Modifier.fillMaxWidth().padding(top = 16.dp, bottom = 4.dp).semantics { heading() },
    )
}

