// An Apply label action's pickers (docs/mail-rules.md rules 25 to 27): one for each label the row
// holds, chosen from the account's own list, with Add label and a remove button where the record
// offers them. Which label a picker holds, what is offered and whether Save is held are the
// core's; this draws the record and sends `SetLabel`, `AddLabel` and `RemoveLabel`.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.RuleActionRow
import uniffi.mailcal_bindings.RuleEditorChange
import uniffi.mailcal_bindings.RuleLabel

/**
 * What a label picker shows while none of the offered labels is chosen: the label the row names
 * that the account does not list (by its name), else the invitation to choose one.
 */
internal fun labelPlaceholder(ctx: android.content.Context, held: RuleLabel): String =
    held.name.takeIf { held.chosen && it.isNotEmpty() } ?: L10n.rules_choose_label(ctx)

/** The row's label pickers under its kind, then Add label. */
@Composable
internal fun RuleActionLabels(
    row: RuleActionRow,
    at: UInt,
    offered: List<RuleLabel>,
    tag: String,
    fields: ControlState,
    send: (RuleEditorChange) -> Unit,
) {
    val ctx = LocalContext.current
    row.labels.forEachIndexed { index, held ->
        val slot = index.toUInt()
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.weight(1f)) {
                // Only the account's labels are items: "Choose a label" is what the picker shows
                // while none is chosen, never a pick that would show no label while the core keeps one.
                ControlDropdown(
                    title = null,
                    labels = offered.map { it.name },
                    selected = offered.indexOfFirst { it.id == held.id && held.known },
                    control = fields,
                    tag = "$tag-label-$index",
                    placeholder = labelPlaceholder(ctx, held),
                ) { send(RuleEditorChange.SetLabel(at, slot, offered[it].id)) }
            }
            if (row.canRemoveLabel) {
                ControlIconButton(
                    R.drawable.ic_close,
                    L10n.rules_remove_label(ctx, RulesWords.counted(slot)),
                    fields,
                    "$tag-remove-label-$index",
                ) { send(RuleEditorChange.RemoveLabel(at, slot)) }
            }
        }
    }
    if (row.needsLabel) RuleRowError(L10n.rules_needs_label(ctx), "$tag-needs-label")
    if (row.canAddLabel) {
        ControlTextButton(
            L10n.rules_add_label(ctx),
            fields,
            "$tag-add-label",
            modifier = Modifier.padding(top = 4.dp),
            icon = R.drawable.ic_add,
        ) { send(RuleEditorChange.AddLabel(at)) }
    }
}
