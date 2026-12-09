// The controls' held look (docs/waiting.md rule 8) and the switch that heads a card, beside
// ControlComponents.kt and part of the same set: every control a page draws from a ControlState
// goes through them.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.mailcal_bindings.ControlState

/**
 * How long a held control keeps its usual look, on a page that opts in (`docs/waiting.md` rule 8):
 * the core's `heldLookAfterMs()`. Null, the default, draws a held control held at once.
 */
internal val LocalHeldLookAfterMs = staticCompositionLocalOf<Long?> { null }

/** What [looksEnabled] remembers of a control between frames. */
private class HeldLook(free: Boolean) {
    // Whether the control was free (enabled) when last seen: a hold begun from there is work
    // elsewhere on the page, and may keep the usual look for a while.
    var free = free

    // A hold begun from free that has not yet run its time.
    var quiet by mutableStateOf(false)
}

/**
 * Whether [control] is drawn as it can be used. Presses are refused whenever it is held; on a page
 * that provides [LocalHeldLookAfterMs], a control that was free and becomes held keeps its usual
 * look until it has been held that long, and a running one keeps it throughout beside its progress,
 * so quick work greys nothing. A control held when first drawn, or held once its own work ends,
 * looks held at once: nothing is running that will free it.
 */
@Composable
internal fun looksEnabled(control: ControlState): Boolean {
    val after = LocalHeldLookAfterMs.current ?: return control.enabled
    val look = remember { HeldLook(control.enabled) }
    val held = !control.enabled && !control.running
    // `free` is still what the last frame saw, so the first frame of a hold begun from free is quiet
    // before the effect below starts its time.
    val begunFromFree = held && look.free
    LaunchedEffect(control.enabled, control.running) {
        val wasFree = look.free
        look.free = control.enabled
        if (held && wasFree) {
            look.quiet = true
            delay(after)
        }
        look.quiet = false
    }
    // Read on every frame, so the frame its time runs out is drawn again.
    val quiet = look.quiet
    return !held || begunFromFree || quiet
}

/**
 * A switch heading a card that stands for one thing (a mail rule): its title, [off] beside the
 * title where it is off so the card keeps its height, and the switch at the end, the whole row one
 * target whose press covers the row. It moves to the position being written at once, the progress
 * inside its thumb.
 */
@Composable
internal fun ControlSwitchTitle(
    title: String,
    off: String?,
    on: Boolean,
    control: ControlState,
    tag: String,
    onChange: (Boolean) -> Unit,
) {
    val looks = looksEnabled(control)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .toggleable(value = on, enabled = looks, role = Role.Switch) { if (control.enabled) onChange(it) }
            .testTag(tag),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // The title and its "Off" take all the width the switch leaves, so the switch sits at the end
        // whatever the title's length.
        Row(modifier = Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
            Text(title, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f, fill = false))
            off?.let {
                Spacer(modifier = Modifier.width(8.dp))
                Text(it, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Spacer(modifier = Modifier.width(8.dp))
        Switch(
            checked = on,
            onCheckedChange = null,
            modifier = Modifier.testTag("$tag-switch"),
            enabled = looks,
            thumbContent = if (control.running) {
                { CircularProgressIndicator(modifier = Modifier.size(14.dp).testTag("$tag-running"), strokeWidth = 2.dp) }
            } else {
                null
            },
        )
    }
}

/**
 * The progress of work a row stands for rather than a control: a spinner while [control] runs,
 * drawn only once it has run longer than the page's held look, so an answer that comes at once
 * flashes nothing (`docs/waiting.md` rule 8). Nothing is drawn for a control that is not running.
 */
@Composable
internal fun ControlRunningMark(control: ControlState, tag: String, modifier: Modifier = Modifier) {
    val after = LocalHeldLookAfterMs.current ?: 0L
    var shown by remember { mutableStateOf(after == 0L) }
    LaunchedEffect(control.running) {
        if (control.running && !shown) {
            delay(after)
            shown = true
        }
        if (!control.running) shown = after == 0L
    }
    if (control.running && shown) {
        CircularProgressIndicator(modifier = modifier.size(20.dp).testTag("$tag-running"), strokeWidth = 2.5.dp)
    }
}
