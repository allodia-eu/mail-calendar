// The scheduling strip, held by the sheet the event editor's summary line opens
// (docs/scheduling-assistant.md rules 15 and 16): the event's days around the chosen time, one row
// per person, scrolling sideways. The names stay at the start while the timeline moves; the chosen
// time is one frame across every row.
//
// The core decides every row and block; this draws them. The editor sends what it holds
// (SchedulingSync) and the core debounces, so nothing here waits or retries.
package eu.allodia.mailcal

import androidx.compose.foundation.Canvas
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.draw.clip
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.offset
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
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingIntent
import uniffi.mailcal_bindings.SchedulingRow
import uniffi.mailcal_bindings.SchedulingRowState
import uniffi.mailcal_bindings.SchedulingSnapshot

private val MIN_LABEL_WIDTH = 112.dp

/** The name column: a third of the width it is given, never less than [MIN_LABEL_WIDTH]. */
internal fun labelWidth(total: Dp): Dp = maxOf(MIN_LABEL_WIDTH, total / 3)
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
internal fun SchedulingStrip(snapshot: SchedulingSnapshot, host: SchedulingHost, window: DayWindow) {
    val ctx = LocalContext.current
    val locale = formattingLocale(LocalConfiguration.current)
    val density = LocalDensity.current
    val sizes = remember(density.fontScale) { StripSizes(density.fontScale) }
    val geometry = remember(density) { SchedulingGeometry(with(density) { PX_PER_HOUR_DP.dp.toPx() }) }
    val follow = remember(geometry) { ChosenFollow(geometry) }
    val scheme = MaterialTheme.colorScheme
    val scroll = rememberScrollState()
    var viewport by remember { mutableIntStateOf(0) }
    val days = snapshot.days.size
    val first = snapshot.days.firstOrNull()?.date.orEmpty()
    val chosen = snapshot.chosen
    val items = remember(snapshot.rows) { stripItems(snapshot.rows) }
    val measurer = rememberTextMeasurer()
    val use24 = android.text.format.DateFormat.is24HourFormat(ctx)
    val labelStyle = MaterialTheme.typography.labelSmall.copy(color = scheme.onSurfaceVariant)
    val dayStyle = MaterialTheme.typography.labelMedium.copy(color = scheme.onSurface)

    // The chosen time is kept in view when it changes, and the person's own scrolling is left alone.
    LaunchedEffect(chosen, viewport > 0) {
        follow.target(chosen, scroll.value, viewport)?.let { scroll.scrollTo(it) }
    }
    // Reaching the last day shown asks for the next.
    LaunchedEffect(first, days) {
        snapshotFlow { scroll.value to viewport }.collect { (offset, width) ->
            if (width > 0 && first.isNotEmpty()) {
                window.scrolled(first, days, geometry.lastVisibleDay(offset, width))?.let(host::send)
            }
        }
    }

    BoxWithConstraints(Modifier.fillMaxWidth().padding(top = 8.dp)) {
    val nameColumn = labelWidth(maxWidth)
    Row(modifier = Modifier.fillMaxWidth().testTag("scheduling-strip")) {
        Column(modifier = Modifier.width(nameColumn)) {
            Spacer(Modifier.height(sizes.header))
            items.forEach { item ->
                when (item) {
                    is StripItem.Heading -> Box(Modifier.height(sizes.heading), contentAlignment = Alignment.BottomStart) {
                        Text(
                            schedulingGroupLabel(ctx, item.group),
                            style = MaterialTheme.typography.labelSmall,
                            color = scheme.onSurfaceVariant,
                        )
                    }
                    is StripItem.Person -> key(item.row.address) { PersonLabel(item.row, snapshot, locale, sizes.row) }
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
                Canvas(Modifier.fillMaxWidth().height(sizes.header).semantics { hideFromAccessibility() }) {
                    for (day in 0 until days) {
                        val date = parseIsoDate(snapshot.days[day].date)
                        val heading = weekdayShort(date, locale) + " " + date.dayOfMonth
                        val top = 2.dp.toPx()
                        val headingHeight = measurer.measure(heading, dayStyle).size.height
                        drawText(measurer, heading, Offset(geometry.x(day, 0) + 4.dp.toPx(), top), dayStyle)
                        for (hour in 3 until 24 step 3) {
                            drawText(
                                measurer,
                                hourLabel(hour, use24),
                                Offset(geometry.x(day, hour * 60) + 3.dp.toPx(), top + headingHeight + 2.dp.toPx()),
                                labelStyle,
                            )
                        }
                    }
                }
                items.forEach { item ->
                    when (item) {
                        is StripItem.Heading -> Spacer(Modifier.height(sizes.heading))
                        is StripItem.Person -> key(item.row.address) {
                            Box(Modifier.fillMaxWidth().height(sizes.row)) {
                                Canvas(Modifier.matchParentSize().semantics { hideFromAccessibility() }) {
                                    drawHourLines(geometry, days, scheme.outlineVariant)
                                    val fill = rowFill(item.row.state)
                                    if (fill != RowFill.NONE) {
                                        val inset = size.height * (1f - BLOCK_SHARE) / 2f
                                        drawHatchFill(
                                            Rect(0f, inset, size.width, size.height - inset),
                                            scheme.onSurface.copy(alpha = fill.alpha),
                                        )
                                    }
                                    (item.row.state as? SchedulingRowState.Answered)?.blocks?.forEach { block ->
                                        val rect = geometry.blockRect(block, size.height, MIN_BLOCK_WIDTH.toPx())
                                        drawSchedulingBlock(rect, kindStyle(block.kind, scheme), scheme.surface)
                                    }
                                }
                                (item.row.state as? SchedulingRowState.Unknown)?.let { unknown ->
                                    UnknownLane(unknown, scroll.value, viewport)
                                }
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
}

/** An unknown row's reason, in secondary text in its lane; it follows the sideways scroll. */
@Composable
private fun UnknownLane(state: SchedulingRowState.Unknown, scroll: Int, viewport: Int) {
    val ctx = LocalContext.current
    val density = LocalDensity.current
    Box(
        Modifier
            .offset { IntOffset(scroll, 0) }
            .width(with(density) { viewport.toDp() })
            .fillMaxHeight()
            .padding(horizontal = 8.dp)
            .testTag("scheduling-unknown-lane"),
        contentAlignment = Alignment.CenterStart,
    ) {
        Text(
            schedulingUnknownLabel(ctx, state.reason),
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun PersonLabel(row: SchedulingRow, snapshot: SchedulingSnapshot, locale: java.util.Locale, height: Dp) {
    val ctx = LocalContext.current
    val state = row.state
    Row(
        modifier = Modifier
            .height(height)
            .fillMaxWidth()
            .testTag("scheduling-row-${row.address}")
            // The whole row is one announcement: who, which group, and what is known of their time.
            .clearAndSetSemantics { contentDescription = schedulingRowSpoken(ctx, row, snapshot, locale) },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (row.showsRoomGlyph()) {
            Box(
                modifier = Modifier
                    .size(28.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.secondaryContainer),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_meeting_room),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSecondaryContainer,
                    modifier = Modifier.size(18.dp).testTag("room-glyph"),
                )
            }
        } else {
            AvatarView(row.avatar, diameter = 28.dp)
        }
        Column(modifier = Modifier.weight(1f).padding(horizontal = 6.dp)) {
            Text(
                row.shownName(),
                style = MaterialTheme.typography.bodySmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            // The address goes under a name, a line of its own rather than a tail of the name's.
            if (row.name?.isNotEmpty() == true) {
                Text(
                    row.address,
                    style = MaterialTheme.typography.labelSmall.copy(lineHeight = 12.sp),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        if (state is SchedulingRowState.Loading) {
            ControlRunningMark(state.control, "scheduling-row-${row.address}", Modifier.padding(end = 4.dp))
        }
    }
}
