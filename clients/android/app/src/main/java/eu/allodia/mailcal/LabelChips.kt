// A label as a chip, and the few a row has room for with their "+N" (docs/labels.md rules 21 and
// 22). The core decides how many fit and says how many it left out; this draws them, in the
// swatch of the active theme, and never counts. A press sends the label's id for a search.
package eu.allodia.mailcal

import android.content.Context
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.LabelLook
import uniffi.mailcal_bindings.Swatch

/** The swatch to draw this label with in the active theme. */
internal fun LabelLook.swatch(dark: Boolean): Swatch = if (dark) this.dark else this.light

/** What the "+N" says and what assistive technology reads in its place; null when nothing is left out. */
internal data class MoreLabels(val text: String, val description: String)

internal fun moreLabels(ctx: Context, more: UInt): MoreLabels? {
    if (more == 0u) return null
    val count = more.toInt()
    return MoreLabels(L10n.labels_more(ctx, count), L10n.labels_more_description(ctx, count))
}

/**
 * A row's accessibility actions, one per label: "Search for the label X". The chips on a list row
 * are drawn only, being too small to press, so this is how a label is searched from there.
 */
internal fun Modifier.labelSearchActions(
    ctx: Context,
    labels: List<LabelLook>,
    onSearch: (LabelLook) -> Unit,
): Modifier = if (labels.isEmpty()) {
    this
} else {
    semantics {
        customActions = labels.map { look ->
            CustomAccessibilityAction(L10n.labels_search_action(ctx, look.name)) {
                onSearch(look)
                true
            }
        }
    }
}

/** One label as a chip. A press (where [onPress] is given) searches for it. */
@Composable
internal fun LabelChip(look: LabelLook, tag: String, onPress: (() -> Unit)? = null) {
    val swatch = look.swatch(LocalAppDark.current)
    val colours = MaterialTheme.colorScheme
    val text = parseHexColor(swatch.text)
    val shape = MaterialTheme.shapes.small
    val body: @Composable () -> Unit = {
        Text(
            text = look.name,
            style = MaterialTheme.typography.labelSmall,
            color = text,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
        )
    }
    val modifier = Modifier.widthIn(max = 160.dp).testTag(tag)
    val fill = parseHexColor(swatch.background)
    val edge = BorderStroke(1.dp, parseHexColor(swatch.border))
    if (onPress != null) {
        // A press is a target of its own: 48dp, whatever the chip's height.
        Surface(
            onClick = onPress,
            shape = shape,
            color = fill,
            border = edge,
            modifier = modifier.minimumInteractiveComponentSize(),
        ) { body() }
    } else {
        Surface(shape = shape, color = fill, border = edge, contentColor = colours.onSurface, modifier = modifier) { body() }
    }
}

/** The chips of a row or the reading header, then "+N" where the core left some out. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun LabelChips(
    labels: List<LabelLook>,
    more: UInt,
    tag: String,
    modifier: Modifier = Modifier,
    onPress: ((LabelLook) -> Unit)? = null,
) {
    val ctx = LocalContext.current
    val left = moreLabels(ctx, more)
    if (labels.isEmpty() && left == null) return
    FlowRow(
        modifier = modifier.testTag(tag),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        labels.forEachIndexed { index, look ->
            LabelChip(look, "$tag-$index", onPress?.let { press -> { press(look) } })
        }
        left?.let {
            Text(
                text = it.text,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp)
                    .semantics { contentDescription = it.description }
                    .testTag("$tag-more"),
            )
        }
    }
}
