// The scheduling strip under the invitees in the event editor (docs/scheduling-assistant.md rule
// 15): the event's days around the chosen time, one row per person, scrolling sideways. The names
// stay at the start while the timeline moves; the chosen time is one frame across every row.
//
// The core decides every row and block; this draws them. The editor sends what it holds
// (SchedulingSync) and the core debounces, so nothing here waits or retries.
package eu.allodia.mailcal

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingIntent
import uniffi.mailcal_bindings.SchedulingRow
import uniffi.mailcal_bindings.SchedulingRowState
import uniffi.mailcal_bindings.SchedulingSnapshot

private val LABEL_WIDTH = 112.dp
private val ROW_HEIGHT = 48.dp
private val HEADING_HEIGHT = 24.dp
private val HEADER_HEIGHT = 36.dp
private const val PX_PER_HOUR_DP = 40f

/** One line of the strip: a group's heading, or a person or room. */
internal sealed interface StripItem {
    data class Heading(val group: SchedulingGroup) : StripItem

    data class Person(val row: SchedulingRow) : StripItem
}

/** The rows with a heading before each group, in the core's order. */
internal fun stripItems(rows: List<SchedulingRow>): List<StripItem> = buildList {
    var group: SchedulingGroup? = null
    rows.forEach { row ->
        if (row.group != group) {
            group = row.group
            add(StripItem.Heading(row.group))
        }
        add(StripItem.Person(row))
    }
}

/**
 * Sends what the editor holds: `Open` when it opens on a calendar that can be asked, `Update` on
 * every change of time or people, `Close` when it goes. Composed only while a strip is offered, so
 * leaving the composition is the close.
 */
@Composable
internal fun SchedulingSync(editor: EventEditorState, host: SchedulingHost, open: SchedulingIntent.Open) {
    val update = editor.schedulingUpdate()
    LaunchedEffect(open) { host.send(open) }
    LaunchedEffect(open, update) { host.send(update) }
    DisposableEffect(Unit) { onDispose { host.send(SchedulingIntent.Close) } }
}

@Composable
internal fun SchedulingStrip(snapshot: SchedulingSnapshot, editor: EventEditorState, host: SchedulingHost) {
    val ctx = LocalContext.current
    val locale = formattingLocale(LocalConfiguration.current)
    val density = LocalDensity.current
    val geometry = remember(density) { SchedulingGeometry(with(density) { PX_PER_HOUR_DP.dp.toPx() }) }
    val scheme = MaterialTheme.colorScheme
    val scroll = rememberScrollState()
    var viewport by remember { mutableIntStateOf(0) }
    val window = remember { DayWindow() }
    val days = snapshot.days.size
    val first = snapshot.days.firstOrNull()?.date.orEmpty()
    val chosen = snapshot.chosen
    val items = remember(snapshot.rows) { stripItems(snapshot.rows) }
    val measurer = rememberTextMeasurer()
    val use24 = android.text.format.DateFormat.is24HourFormat(ctx)
    val labelStyle = MaterialTheme.typography.labelSmall.copy(color = scheme.onSurfaceVariant)
    val dayStyle = MaterialTheme.typography.labelMedium.copy(color = scheme.onSurface)

    LaunchedEffect(editor.startDate) { window.eventDayChanged(editor.startDate.toString())?.let(host::send) }
    // The chosen time is kept in view: opened on, and followed when a suggestion or a field moves it.
    LaunchedEffect(chosen, viewport, days) {
        if (viewport > 0 && !geometry.isVisible(chosen, scroll.value, viewport)) {
            scroll.scrollTo(geometry.scrollFor(chosen))
        }
    }
    // Reaching the last day shown asks for the next.
    LaunchedEffect(first, days) {
        snapshotFlow { scroll.value to viewport }.collect { (offset, width) ->
            if (width > 0 && first.isNotEmpty()) {
                window.scrolled(first, days, geometry.lastVisibleDay(offset, width))?.let(host::send)
            }
        }
    }

    Row(modifier = Modifier.fillMaxWidth().padding(top = 8.dp).testTag("scheduling-strip")) {
        Column(modifier = Modifier.width(LABEL_WIDTH)) {
            Spacer(Modifier.height(HEADER_HEIGHT))
            items.forEach { item ->
                when (item) {
                    is StripItem.Heading -> Box(Modifier.height(HEADING_HEIGHT), contentAlignment = Alignment.BottomStart) {
                        Text(
                            schedulingGroupLabel(ctx, item.group),
                            style = MaterialTheme.typography.labelSmall,
                            color = scheme.onSurfaceVariant,
                        )
                    }
                    is StripItem.Person -> PersonLabel(item.row, snapshot, locale)
                }
            }
        }
        Box(
            modifier = Modifier
                .weight(1f)
                .onSizeChanged { viewport = it.width }
                .horizontalScroll(scroll),
        ) {
            Column(modifier = Modifier.width(with(density) { geometry.width(days).toDp() })) {
                Canvas(Modifier.fillMaxWidth().height(HEADER_HEIGHT).semantics { hideFromAccessibility() }) {
                    for (day in 0 until days) {
                        val date = parseIsoDate(snapshot.days[day].date)
                        val heading = weekdayShort(date, locale) + " " + date.dayOfMonth
                        drawText(measurer, heading, Offset(geometry.x(day, 0) + 4.dp.toPx(), 2.dp.toPx()), dayStyle)
                        for (hour in 3 until 24 step 3) {
                            drawText(
                                measurer,
                                hourLabel(hour, use24),
                                Offset(geometry.x(day, hour * 60) + 3.dp.toPx(), 20.dp.toPx()),
                                labelStyle,
                            )
                        }
                    }
                }
                items.forEach { item ->
                    when (item) {
                        is StripItem.Heading -> Spacer(Modifier.height(HEADING_HEIGHT))
                        is StripItem.Person -> Canvas(
                            Modifier.fillMaxWidth().height(ROW_HEIGHT).semantics { hideFromAccessibility() },
                        ) {
                            drawHourLines(geometry, days, scheme.outlineVariant)
                            (item.row.state as? SchedulingRowState.Answered)?.blocks?.forEach { block ->
                                val rect = geometry.blockRect(block, size.height, 8.dp.toPx(), MIN_BLOCK_WIDTH.toPx())
                                drawSchedulingBlock(rect, kindStyle(block.kind, scheme), scheme.surface)
                            }
                        }
                    }
                }
            }
            Canvas(Modifier.matchParentSize().semantics { hideFromAccessibility() }) {
                drawChosenFrame(geometry, chosen, days, scheme.primary)
            }
        }
    }
}

@Composable
private fun PersonLabel(row: SchedulingRow, snapshot: SchedulingSnapshot, locale: java.util.Locale) {
    val ctx = LocalContext.current
    val state = row.state
    Row(
        modifier = Modifier
            .height(ROW_HEIGHT)
            .fillMaxWidth()
            .testTag("scheduling-row-${row.address}")
            // The whole row is one announcement: who, which group, and what is known of their time.
            .clearAndSetSemantics { contentDescription = schedulingRowSpoken(ctx, row, snapshot, locale) },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AvatarView(row.avatar, diameter = 28.dp)
        Column(modifier = Modifier.weight(1f).padding(horizontal = 6.dp)) {
            Text(
                row.shownName(),
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (state is SchedulingRowState.Unknown) {
                Text(
                    schedulingUnknownLabel(ctx, state.reason),
                    style = MaterialTheme.typography.labelSmall.copy(lineHeight = 12.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (state is SchedulingRowState.Loading) {
            ControlRunningMark(state.control, "scheduling-row-${row.address}")
        }
    }
}
