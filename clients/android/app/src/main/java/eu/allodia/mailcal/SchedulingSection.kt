// Everything the scheduling assistant adds to the invitee section of the event editor: the strip,
// the summary under it, a legend for the kinds drawn, and the suggested times as chips
// (docs/scheduling-assistant.md rules 10 to 12, 15). A server that cannot show busy times gets one
// line in place of all of it.
package eu.allodia.mailcal

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AssistChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.hideFromAccessibility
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
    val snapshot = host.snapshot ?: return
    snapshot.notOffered?.let {
        SchedulingNote(schedulingNotOfferedLabel(ctx, it))
        return
    }
    CompositionLocalProvider(LocalHeldLookAfterMs provides host.heldLookAfterMs) {
        SchedulingStrip(snapshot, editor, host)
        SchedulingSummary(snapshot)
        SchedulingLegend(snapshot.legendKinds())
        SchedulingSuggestions(snapshot, editor)
    }
}

@Composable
private fun SchedulingNote(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 8.dp).testTag("scheduling-not-offered"),
    )
}

@Composable
private fun SchedulingSummary(snapshot: SchedulingSnapshot) {
    val ctx = LocalContext.current
    val free = snapshot.everyoneFree
    Text(
        text = schedulingSummary(ctx, free),
        style = MaterialTheme.typography.bodyMedium,
        color = if (free == false) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
        modifier = Modifier.padding(top = 8.dp).testTag("scheduling-summary"),
    )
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
private fun SchedulingSuggestions(snapshot: SchedulingSnapshot, editor: EventEditorState) {
    val ctx = LocalContext.current
    val locale = formattingLocale(LocalConfiguration.current)
    if (snapshot.suggestions.isEmpty()) {
        // Said only once everyone has been asked, and never for an all-day event, which has none.
        if (!editor.allDay && !snapshot.isLoading()) {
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
                onClick = { editor.applySuggestion(suggestion) },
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
