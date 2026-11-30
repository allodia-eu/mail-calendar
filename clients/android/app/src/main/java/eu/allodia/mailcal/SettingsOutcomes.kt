// What a change on a Settings page the core holds came to (Settings → Rules, docs/mail-rules.md
// rule 21; Settings → Automatic replies, docs/automatic-replies.md rule 13): a lasting outcome as a
// line where the person is, said once by an announcer; a transient one, a confirmation that needs
// no reading, as a snackbar that takes no room, so nothing on the page moves. Each page words its
// own record into a SaidOutcome; these views only draw it.
package eu.allodia.mailcal

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider

/**
 * An outcome as its page words it: [serial] from the core's record, which grows with each change,
 * its [lines], whether it is [transient], and whether it reports something that did not go as asked
 * ([failure]), which is drawn as an error.
 */
internal data class SaidOutcome(val serial: ULong, val lines: List<String>, val transient: Boolean, val failure: Boolean)

/** What a change came to, a line each, drawn as an error where it did not go as asked. */
@Composable
internal fun OutcomeText(outcome: SaidOutcome, tag: String) {
    val color = if (outcome.failure) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant
    Column(modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag(tag)) {
        outcome.lines.forEach { Text(it, style = MaterialTheme.typography.bodyMedium, color = color) }
    }
}

/**
 * Says each new outcome to assistive technology once, by its serial: a node that is always there,
 * a polite live region whose own description changes, as the notices' announcer does. The
 * description is emptied for a frame first, so the same words arriving again are said again. The
 * outcome standing when the node first draws was said before, and is not said again.
 */
@Composable
internal fun OutcomeAnnouncer(outcome: SaidOutcome?, tag: String) {
    val serials = remember { OutcomeSerials(outcome?.serial) }
    var said by remember { mutableStateOf("") }
    LaunchedEffect(outcome?.serial) {
        if (outcome == null || !serials.fresh(outcome.serial)) return@LaunchedEffect
        said = ""
        withFrameNanos { }
        said = outcome.lines.joinToString("\n")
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

/**
 * Shows each new transient outcome once, by its serial, as a snackbar at the foot of the window: in
 * a popup, so it takes no room on the page and nothing under it moves. The outcome standing when the
 * page opened was shown before, and is not shown again.
 */
@Composable
internal fun OutcomeSnackbar(outcome: SaidOutcome?, tag: String) {
    val host = remember { SnackbarHostState() }
    val serials = remember { OutcomeSerials(outcome?.serial) }
    LaunchedEffect(outcome?.serial) {
        if (outcome == null || !outcome.transient || !serials.fresh(outcome.serial)) return@LaunchedEffect
        host.showSnackbar(outcome.lines.joinToString("\n"))
    }
    if (host.currentSnackbarData == null) return
    Popup(popupPositionProvider = WindowFoot) {
        SnackbarHost(host, modifier = Modifier.padding(16.dp).testTag(tag))
    }
}

/** A plain line of explanation under or between controls. */
@Composable
internal fun SettingsNote(text: String, tag: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(vertical = 4.dp).testTag(tag),
    )
}

/** The foot of the window, centred, whatever the page under it is scrolled to. */
private object WindowFoot : PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: IntRect,
        windowSize: IntSize,
        layoutDirection: LayoutDirection,
        popupContentSize: IntSize,
    ): IntOffset = IntOffset(
        (windowSize.width - popupContentSize.width) / 2,
        windowSize.height - popupContentSize.height,
    )
}
