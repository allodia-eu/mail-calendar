// The dialogs of Settings → Labels (docs/labels.md rules 14 to 17): a name checked as it is typed,
// with the colours the account takes beside it where a label is made, and the colour on its own.
// The core answers the name check from its memory on each keystroke; Save is enabled only on
// `Valid`, and each refusal is worded from the catalog.
package eu.allodia.mailcal

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.LabelNameCheck
import uniffi.mailcal_bindings.LabelPaletteColour
import uniffi.mailcal_bindings.LabelRow

/** The line under a name field: nothing until something was typed, then the core's refusal. */
internal fun nameLine(ctx: android.content.Context, check: LabelNameCheck, typed: String): String? =
    (check as? LabelNameCheck.Refused)?.takeIf { typed.isNotEmpty() }?.let { LabelsWords.problem(ctx, it.problem) }

/** Whether Save is enabled: the core said `Valid`, and the name is not the one the label has. */
internal fun canSaveName(check: LabelNameCheck, name: String, initial: String): Boolean =
    check == LabelNameCheck.Valid && name != initial

/** A name and, where [colours] are offered, a colour (or none), for a new label or a rename. */
@Composable
internal fun LabelNameDialog(
    title: String,
    confirm: String,
    initial: String,
    colours: List<LabelPaletteColour>,
    initialColour: String?,
    check: (String) -> LabelNameCheck,
    onConfirm: (name: String, colour: String?) -> Unit,
    onClose: () -> Unit,
) {
    val ctx = LocalContext.current
    var name by rememberSaveable { mutableStateOf(initial) }
    var colour by rememberSaveable { mutableStateOf(initialColour) }
    // Read from the core's memory per keystroke.
    val result = remember(name) { check(name) }
    val problem = nameLine(ctx, result, name)
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(title) },
        text = {
            Column {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(L10n.labels_name(ctx)) },
                    singleLine = true,
                    isError = problem != null,
                    supportingText = problem?.let { { Text(it) } },
                    modifier = Modifier.fillMaxWidth().testTag("$LABELS_TAG-name"),
                )
                if (colours.isNotEmpty()) {
                    Text(
                        L10n.labels_colour(ctx),
                        style = MaterialTheme.typography.labelLarge,
                        modifier = Modifier.padding(top = 16.dp, bottom = 8.dp),
                    )
                    LabelColourChoices(colours, colour) { colour = it }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = {
                    onConfirm(name, colour)
                    onClose()
                },
                enabled = canSaveName(result, name, initial),
                modifier = Modifier.testTag("$LABELS_TAG-confirm"),
            ) { Text(confirm) }
        },
        dismissButton = { TextButton(onClick = onClose) { Text(L10n.action_cancel(ctx)) } },
    )
}

/** The colour of a label on its own: pressing one sends it, and so does No colour. */
@Composable
internal fun LabelColourDialog(
    label: LabelRow,
    colours: List<LabelPaletteColour>,
    onPick: (String?) -> Unit,
    onClose: () -> Unit,
) {
    val ctx = LocalContext.current
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(L10n.labels_colour(ctx)) },
        text = {
            LabelColourChoices(colours, label.look.colour) {
                onPick(it)
                onClose()
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onClose) { Text(L10n.action_cancel(ctx)) } },
    )
}

/** The palette as dots, the chosen one ticked, then No colour. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun LabelColourChoices(colours: List<LabelPaletteColour>, chosen: String?, onChoose: (String?) -> Unit) {
    val ctx = LocalContext.current
    val dark = LocalAppDark.current
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.testTag("$LABELS_TAG-colours"),
    ) {
        colours.forEachIndexed { index, colour ->
            val swatch = if (dark) colour.dark else colour.light
            val on = colour.colour == chosen
            Box(
                contentAlignment = Alignment.Center,
                modifier = Modifier
                    .size(40.dp)
                    .clip(CircleShape)
                    .background(parseHexColor(swatch.background))
                    .border(if (on) 3.dp else 1.dp, parseHexColor(swatch.border), CircleShape)
                    .clickable(role = Role.RadioButton) { onChoose(colour.colour) }
                    .semantics {
                        selected = on
                        // By its place in the palette, never its hex value (docs/labels.md rule 11).
                        contentDescription = L10n.labels_colour_number(ctx, (index + 1).toString(), colours.size)
                    }
                    .testTag("$LABELS_TAG-colour-${colour.colour}"),
            ) {
                if (on) {
                    Icon(
                        painter = painterResource(R.drawable.ic_check),
                        contentDescription = null,
                        tint = parseHexColor(swatch.text),
                        modifier = Modifier.size(20.dp),
                    )
                }
            }
        }
        FilterChip(
            selected = chosen == null,
            onClick = { onChoose(null) },
            label = { Text(L10n.labels_colour_none(ctx)) },
            modifier = Modifier.testTag("$LABELS_TAG-colour-none"),
        )
    }
}
