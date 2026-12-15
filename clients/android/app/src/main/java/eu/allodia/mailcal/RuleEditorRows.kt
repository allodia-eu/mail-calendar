// The rule editor's rows (docs/mail-rules.md rules 13 to 17): a condition or exception with its
// kind, operator, header field and values, and an action with its kind, folder and addresses. Each
// draws what its record carries and sends one `RuleEditorChange` per edit; every pick it offers is
// one the record lists.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.RuleActionKind
import uniffi.mailcal_bindings.RuleActionRow
import uniffi.mailcal_bindings.RuleConditionKind
import uniffi.mailcal_bindings.RuleConditionList
import uniffi.mailcal_bindings.RuleConditionRow
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RuleFolder
import uniffi.mailcal_bindings.RuleLabel
import uniffi.mailcal_bindings.RuleLoss
import uniffi.mailcal_bindings.RulePart
import uniffi.mailcal_bindings.RuleSizeUnit

internal const val RULE_EDITOR_TAG = "rule-editor"

internal fun ruleConditionTag(list: RuleConditionList, row: Int): String = when (list) {
    RuleConditionList.CONDITIONS -> "$RULE_EDITOR_TAG-condition-$row"
    RuleConditionList.EXCEPTIONS -> "$RULE_EDITOR_TAG-exception-$row"
}

internal fun ruleActionTag(row: Int) = "$RULE_EDITOR_TAG-action-$row"

/** One condition or exception row, numbered [index] in its [list]. */
@Composable
internal fun RuleConditionRowView(
    list: RuleConditionList,
    index: Int,
    row: RuleConditionRow,
    menu: KindMenu<RuleConditionKind>,
    problems: List<RuleLoss>,
    fields: ControlState,
    send: (RuleEditorChange) -> Unit,
) {
    val ctx = LocalContext.current
    val tag = ruleConditionTag(list, index)
    val at = index.toUInt()
    val part = RulesWords.part(
        ctx,
        if (list == RuleConditionList.CONDITIONS) RulePart.Condition(at) else RulePart.Exception(at),
    )
    val newValue = remember { NewFieldFocus() }
    val lastValue = remember { FocusRequester() }
    RuleRowCard(tag) {
        RuleKindHeader(
            title = part,
            labels = menu.kinds.map { RulesWords.conditionKind(ctx, it) },
            selected = menu.kinds.indexOf(row.kind),
            moreFrom = menu.moreFrom,
            placeholder = RulesWords.conditionKind(ctx, row.kind),
            removeLabel = if (list == RuleConditionList.CONDITIONS) {
                L10n.rules_remove_condition(ctx, RulesWords.counted(at))
            } else {
                L10n.rules_remove_exception(ctx, RulesWords.counted(at))
            },
            fields = fields,
            tag = tag,
            onPick = { send(RuleEditorChange.SetConditionKind(list, at, menu.kinds[it])) },
            onRemove = { send(RuleEditorChange.RemoveCondition(list, at)) },
        )
        val operators = row.operators.map { RulesWords.operator(ctx, it) }
        val pickOperator = { position: Int -> send(RuleEditorChange.SetOperator(list, at, row.operators[position])) }
        if (row.operators.size == 2) {
            ControlSegmented(operators, row.operators.indexOf(row.operator), fields, "$tag-operator") { pickOperator(it) }
        } else if (row.operators.size > 2) {
            // Three words side by side do not fit a phone's row.
            ControlDropdown(null, operators, row.operators.indexOf(row.operator), fields, "$tag-operator") { pickOperator(it) }
        } else {
            row.operator?.let { Text(RulesWords.operator(ctx, it), style = MaterialTheme.typography.bodyMedium) }
        }
        HeldFields(fields) { enabled ->
            row.header?.let { header ->
                RuleTextField(
                    text = header.text,
                    label = L10n.rules_header_name(ctx),
                    refusal = header.refusal,
                    enabled = enabled,
                    tag = "$tag-header",
                ) { send(RuleEditorChange.SetHeader(list, at, it)) }
            }
            val label = if (row.sizeUnit != null) L10n.rules_size(ctx) else L10n.rules_value(ctx)
            FocusNewField(newValue, lastValue, row.values.size)
            row.values.forEachIndexed { value, field ->
                key(value) {
                    RuleValueLine(
                        removeLabel = L10n.rules_remove_value(ctx, RulesWords.counted(value.toUInt()))
                            .takeIf { row.canRemoveValue },
                        fields = fields,
                        tag = "$tag-remove-value-$value",
                        onRemove = { send(RuleEditorChange.RemoveValue(list, at, value.toUInt())) },
                    ) { modifier ->
                        RuleTextField(
                            text = field.text,
                            label = label,
                            refusal = field.refusal,
                            enabled = enabled,
                            tag = "$tag-value-$value",
                            modifier = if (value == row.values.lastIndex) modifier.focusRequester(lastValue) else modifier,
                            keyboard = if (row.sizeUnit != null) KeyboardType.Number else KeyboardType.Text,
                        ) { send(RuleEditorChange.SetValue(list, at, value.toUInt(), it)) }
                    }
                }
            }
        }
        row.sizeUnit?.let { unit ->
            ControlSegmented(
                RulesWords.sizeUnits.map { RulesWords.sizeUnit(ctx, it) },
                RulesWords.sizeUnits.indexOf(unit),
                fields,
                "$tag-unit",
            ) { send(RuleEditorChange.SetSizeUnit(list, at, RulesWords.sizeUnits[it])) }
        }
        if (row.canAddValue) {
            ControlTextButton(L10n.rules_add_value(ctx), fields, "$tag-add-value", icon = R.drawable.ic_add) {
                newValue.added(row.values.size)
                send(RuleEditorChange.AddValue(list, at))
            }
        }
        RuleRowProblems(problems, tag)
    }
}

/** One action row, numbered [index]. */
@Composable
internal fun RuleActionRowView(
    index: Int,
    row: RuleActionRow,
    menu: KindMenu<RuleActionKind>,
    folders: List<RuleFolder>,
    labels: List<RuleLabel>,
    problems: List<RuleLoss>,
    fields: ControlState,
    send: (RuleEditorChange) -> Unit,
) {
    val ctx = LocalContext.current
    val tag = ruleActionTag(index)
    val at = index.toUInt()
    val part = RulesWords.part(ctx, RulePart.Action(at))
    val newAddress = remember { NewFieldFocus() }
    val lastAddress = remember { FocusRequester() }
    RuleRowCard(tag) {
        RuleKindHeader(
            title = part,
            labels = menu.kinds.map { RulesWords.actionKind(ctx, it) },
            selected = menu.kinds.indexOf(row.kind),
            moreFrom = menu.moreFrom,
            placeholder = RulesWords.actionKind(ctx, row.kind),
            removeLabel = L10n.rules_remove_action(ctx, RulesWords.counted(at)),
            fields = fields,
            tag = tag,
            onPick = { send(RuleEditorChange.SetActionKind(at, menu.kinds[it])) },
            onRemove = { send(RuleEditorChange.RemoveAction(at)) },
        )
        if (row.destructive) RuleRowWarning(L10n.rules_action_delete_warning(ctx), "$tag-delete-warning")
        if (row.takesFolder) {
            // Only the folders are items: "Choose a folder" is what the picker shows while none is
            // chosen, never a pick that would show no folder while the core keeps one.
            ControlDropdown(
                title = null,
                labels = folders.map { "\u2003".repeat(it.depth.toInt()) + RulesWords.folder(ctx, it) },
                selected = folders.indexOfFirst { it.key == row.folder },
                control = fields,
                tag = "$tag-folder",
                placeholder = folderPlaceholder(ctx, row),
                shown = folders.map { RulesWords.folderPath(ctx, it) },
            ) { send(RuleEditorChange.SetFolder(at, folders[it].key)) }
            if (row.needsFolder) RuleRowError(L10n.rules_needs_folder(ctx), "$tag-needs-folder")
        }
        if (row.takesLabels) RuleActionLabels(row, at, labels, tag, fields, send)
        HeldFields(fields) { enabled ->
            val label = L10n.rules_address(ctx)
            FocusNewField(newAddress, lastAddress, row.addresses.size)
            row.addresses.forEachIndexed { address, field ->
                key(address) {
                    RuleValueLine(
                        removeLabel = L10n.rules_remove_address(ctx, RulesWords.counted(address.toUInt()))
                            .takeIf { row.canRemoveAddress },
                        fields = fields,
                        tag = "$tag-remove-address-$address",
                        onRemove = { send(RuleEditorChange.RemoveAddress(at, address.toUInt())) },
                    ) { modifier ->
                        RuleTextField(
                            text = field.text,
                            label = label,
                            refusal = field.refusal,
                            enabled = enabled,
                            tag = "$tag-address-$address",
                            modifier = if (address == row.addresses.lastIndex) modifier.focusRequester(lastAddress) else modifier,
                            keyboard = KeyboardType.Email,
                        ) { send(RuleEditorChange.SetAddress(at, address.toUInt(), it)) }
                    }
                }
            }
        }
        if (row.canAddAddress) {
            ControlTextButton(L10n.rules_add_address(ctx), fields, "$tag-add-address", icon = R.drawable.ic_add) {
                newAddress.added(row.addresses.size)
                send(RuleEditorChange.AddAddress(at))
            }
        }
        RuleRowProblems(problems, tag)
    }
}

/**
 * What the folder picker shows while no folder it offers is chosen, in the record's order: the
 * folder the account has but the picker does not offer, the role it files into by, the path the
 * rule names, a folder the account no longer has; otherwise the invitation to choose one.
 */
private fun folderPlaceholder(ctx: Context, row: RuleActionRow): String =
    row.folderName
        ?: row.folderRole?.let { RulesWords.role(ctx, it) }
        ?: row.folderPath
        ?: L10n.rules_summary_unknown_folder(ctx).takeIf { row.folderGone }
        ?: L10n.rules_choose_folder(ctx)

/** A row's frame. */
@Composable
private fun RuleRowCard(tag: String, content: @Composable () -> Unit) {
    OutlinedCard(modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag(tag)) {
        Column(modifier = Modifier.fillMaxWidth().padding(12.dp)) { content() }
    }
}

/** The row's kind picker under its number, and level with the picker the button that removes the row. */
@Composable
private fun RuleKindHeader(
    title: String,
    labels: List<String>,
    selected: Int,
    placeholder: String,
    moreFrom: Int?,
    removeLabel: String,
    fields: ControlState,
    tag: String,
    onPick: (Int) -> Unit,
    onRemove: () -> Unit,
) {
    Text(title, style = MaterialTheme.typography.labelLarge)
    Row(verticalAlignment = Alignment.CenterVertically) {
        Column(modifier = Modifier.weight(1f)) {
            ControlDropdown(
                title = null,
                labels = labels,
                selected = selected,
                control = fields,
                tag = "$tag-kind",
                placeholder = placeholder,
                moreFrom = moreFrom,
                moreLabel = L10n.rules_more_options(LocalContext.current),
                onPick = onPick,
            )
        }
        ControlIconButton(R.drawable.ic_close, removeLabel, fields, "$tag-remove", onClick = onRemove)
    }
}

/** A value's field, with its remove button where [removeLabel] says one is offered. */
@Composable
private fun RuleValueLine(
    removeLabel: String?,
    fields: ControlState,
    tag: String,
    onRemove: () -> Unit,
    field: @Composable (Modifier) -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        field(Modifier.weight(1f))
        removeLabel?.let { ControlIconButton(R.drawable.ic_close, it, fields, tag, onClick = onRemove) }
    }
}

/** Gives focus, and so the keyboard, to the field "Add" made once the record holds it. */
@Composable
private fun FocusNewField(added: NewFieldFocus, last: FocusRequester, count: Int) {
    LaunchedEffect(count) {
        if (!added.arrived(count)) return@LaunchedEffect
        // After the frame that lays the new field out, so the requester is on it.
        withFrameNanos { }
        runCatching { last.requestFocus() }
    }
}

/** What the account would not keep of this row, beside it. */
@Composable
private fun RuleRowProblems(problems: List<RuleLoss>, tag: String) {
    val ctx = LocalContext.current
    problems.forEachIndexed { index, loss ->
        RuleRowError(RulesWords.lossReason(ctx, loss.reason), "$tag-problem-$index")
    }
}

/** A warning beside a row that does something that cannot be taken back, under its glyph. */
@Composable
private fun RuleRowWarning(text: String, tag: String) {
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 4.dp).testTag(tag)) {
        Icon(
            painter = painterResource(R.drawable.ic_warning),
            contentDescription = null,
            tint = MaterialTheme.colorScheme.error,
            modifier = Modifier.size(16.dp),
        )
        Spacer(modifier = Modifier.width(6.dp))
        Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
    }
}

@Composable
internal fun RuleRowError(text: String, tag: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.error,
        modifier = Modifier.padding(vertical = 4.dp).testTag(tag),
    )
}
