// Everything the scheduling assistant adds to the invitee section of the event editor: one summary
// line, and the sheet it opens holding the strip, a legend for the kinds drawn and the suggested
// times as chips (docs/scheduling-assistant.md rules 10 to 12, 15). A server that cannot show busy
// times gets one line in place of all of it.
package eu.allodia.mailcal

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AssistChip
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.SchedulingBlockKind
import uniffi.mailcal_bindings.SchedulingSnapshot

@Composable
internal fun SchedulingSection(editor: EventEditorState, host: SchedulingHost?) {
    val ctx = LocalContext.current
    if (host == null || !editor.canInvite || editor.calendar == null) return
    val open = editor.schedulingOpen()
    if (open == null) {
        SchedulingNote(L10n.scheduling_not_offered_server(ctx))
        return
    }
    SchedulingSync(editor, host, open)
    // The window lives as long as the editor, not the sheet: the event moving to another day asks
    // for that day with the sheet closed, so the summary answers for it and a sheet opened later
    // starts on it.
    val window = remember { DayWindow() }
    LaunchedEffect(editor.startDate) { window.eventDayChanged(editor.startDate.toString())?.let(host::send) }
    val snapshot = host.snapshot ?: return
    snapshot.notOffered?.let {
        SchedulingNote(schedulingNotOfferedLabel(ctx, it))
        return
    }
    // Returning before the saved state below drops the open sheet on purpose: with nobody to ask
    // there is nothing to show, and the sheet does not come back open when someone is added.
    if (!snapshot.hasOthers()) return
    var sheetOpen by rememberSaveable { mutableStateOf(false) }
    SchedulingSummary(snapshot) { sheetOpen = true }
    if (sheetOpen) {
        CompositionLocalProvider(LocalHeldLookAfterMs provides host.heldLookAfterMs) {
            SchedulingSheet(snapshot, editor, host, window) { sheetOpen = false }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SchedulingSheet(
    snapshot: SchedulingSnapshot,
    editor: EventEditorState,
    host: SchedulingHost,
    window: DayWindow,
    onClose: () -> Unit,
) {
    ModalBottomSheet(
        onDismissRequest = onClose,
        sheetState = rememberFullSheetState(),
        modifier = Modifier.testTag("scheduling-sheet"),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .navigationBarsPadding()
                .padding(horizontal = 16.dp)
                .padding(bottom = 16.dp),
        ) {
            Text(
                text = L10n.scheduling_find_time(LocalContext.current),
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.padding(bottom = 8.dp).semantics { heading() }.testTag("scheduling-sheet-title"),
            )
            SchedulingStrip(snapshot, host, window)
            SchedulingLegend(snapshot.legendKinds())
            SchedulingSuggestions(snapshot, editor, onChosen = onClose)
        }
    }
}

@Composable
private fun SchedulingNote(text: String) {
    FormRow(null, "scheduling-note") {
        Text(
            text = text,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 8.dp).testTag("scheduling-not-offered"),
        )
    }
}

@Composable
private fun SchedulingSummary(snapshot: SchedulingSnapshot, onOpen: () -> Unit) {
    val ctx = LocalContext.current
    val verdict = schedulingVerdict(ctx, snapshot)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .clickable(role = Role.Button, onClick = onOpen)
            // Spoken as the label, then the verdict.
            .semantics(mergeDescendants = true) {}
            .testTag("scheduling-summary"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(ICON_COLUMN)) {
            Icon(
                painter = painterResource(R.drawable.ic_calendar_clock),
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(24.dp).testTag("form-icon-find-time"),
            )
        }
        Column(Modifier.weight(1f).padding(vertical = 6.dp)) {
            Text(
                text = L10n.scheduling_find_time(ctx),
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.primary,
            )
            Text(
                text = verdict,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Icon(
            painter = painterResource(R.drawable.ic_keyboard_arrow_right),
            contentDescription = null,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SchedulingLegend(kinds: List<SchedulingBlockKind>) {
    if (kinds.isEmpty()) return
    val ctx = LocalContext.current
    val scheme = MaterialTheme.colorScheme
    FlowRow(
        modifier = Modifier.padding(top = 4.dp).testTag("scheduling-legend"),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        kinds.forEach { kind ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Canvas(Modifier.size(14.dp).semantics { hideFromAccessibility() }) {
                    drawSchedulingBlock(Rect(0f, 0f, size.width, size.height), kindStyle(kind, scheme), scheme.surface)
                }
                Text(
                    text = schedulingKindLabel(ctx, kind),
                    style = MaterialTheme.typography.labelSmall,
                    color = scheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 4.dp),
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SchedulingSuggestions(snapshot: SchedulingSnapshot, editor: EventEditorState, onChosen: () -> Unit) {
    val ctx = LocalContext.current
    val locale = formattingLocale(LocalConfiguration.current)
    if (snapshot.suggestions.isEmpty()) {
        if (snapshot.noTimeFound) {
            Text(
                text = L10n.scheduling_suggestions_none(ctx),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 8.dp).testTag("scheduling-suggestions-none"),
            )
        }
        return
    }
    Text(
        text = L10n.scheduling_suggestions_title(ctx),
        style = MaterialTheme.typography.labelLarge,
        modifier = Modifier.padding(top = 12.dp),
    )
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        snapshot.suggestions.forEachIndexed { index, suggestion ->
            val note = schedulingSuggestionNote(ctx, suggestion)
            AssistChip(
                onClick = {
                    editor.applySuggestion(suggestion)
                    onChosen()
                },
                modifier = Modifier.testTag("scheduling-suggestion-$index"),
                label = {
                    Column {
                        Text(schedulingSuggestionLabel(suggestion, locale))
                        if (note.isNotEmpty()) {
                            Text(
                                note,
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                },
            )
        }
    }
}
