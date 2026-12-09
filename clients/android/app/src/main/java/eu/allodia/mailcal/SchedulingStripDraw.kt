// How the scheduling strip's blocks are painted: one look per kind, none of them by colour alone.
// A tentative period takes the calendar's hold treatment (hatched edge, dashed border); time with
// no information is hatched all over and never left looking free; the meeting being edited is a
// solid block with a heavy border. The geometry is the core's (day, minute) times pixels per hour.
package eu.allodia.mailcal

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.unit.dp
import uniffi.mailcal_bindings.SchedulingBlock
import uniffi.mailcal_bindings.SchedulingBlockKind
import uniffi.mailcal_bindings.SchedulingChosen
import uniffi.mailcal_bindings.SchedulingGroup
import uniffi.mailcal_bindings.SchedulingRow
import uniffi.mailcal_bindings.SchedulingRowState

/** How a kind is filled. */
internal enum class BlockLook { SOLID, HOLD, HATCHED, OUTLINED, THIS_MEETING }

/** A kind's colour and look; also what the legend swatch draws. */
internal data class KindStyle(val color: Color, val look: BlockLook)

internal fun kindStyle(kind: SchedulingBlockKind, scheme: ColorScheme): KindStyle = when (kind) {
    SchedulingBlockKind.BUSY -> KindStyle(scheme.primary, BlockLook.SOLID)
    SchedulingBlockKind.TENTATIVE -> KindStyle(scheme.primary, BlockLook.HOLD)
    SchedulingBlockKind.OUT_OF_OFFICE -> KindStyle(scheme.tertiary, BlockLook.SOLID)
    SchedulingBlockKind.WORKING_ELSEWHERE -> KindStyle(scheme.tertiary, BlockLook.OUTLINED)
    SchedulingBlockKind.UNAVAILABLE -> KindStyle(scheme.onSurfaceVariant.copy(alpha = 0.35f), BlockLook.SOLID)
    SchedulingBlockKind.THIS_MEETING -> KindStyle(scheme.secondary, BlockLook.THIS_MEETING)
    SchedulingBlockKind.NO_INFORMATION -> KindStyle(scheme.onSurfaceVariant, BlockLook.HATCHED)
}

/**
 * What a row's strip holds besides its blocks. A row with no answer is never left empty, which
 * reads as free: an unknown one is hatched as No information, a loading one the same, fainter.
 */
internal enum class RowFill(val alpha: Float) {
    NONE(0f),
    NO_INFORMATION(0.55f),
    NO_INFORMATION_FAINT(0.25f),
}

internal fun rowFill(state: SchedulingRowState): RowFill = when (state) {
    is SchedulingRowState.Answered -> RowFill.NONE
    is SchedulingRowState.Unknown -> RowFill.NO_INFORMATION
    is SchedulingRowState.Loading -> RowFill.NO_INFORMATION_FAINT
}

/** Whether the row stands for a room, which is drawn with a room glyph instead of initials. */
internal fun SchedulingRow.showsRoomGlyph(): Boolean = group == SchedulingGroup.ROOMS

private val HATCH_STEP = 5.dp
private val CORNER = 3.dp
private val MIN_BLOCK = 2.dp

/** The rectangle of [block] in a row [height] tall, inset [inset] above and below. */
internal fun SchedulingGeometry.blockRect(block: SchedulingBlock, height: Float, inset: Float, min: Float): Rect {
    val left = x(block.day.toInt(), block.startMinutes.toInt())
    val right = x(block.day.toInt(), block.endMinutes.toInt())
    return Rect(left, inset, maxOf(right, left + min), height - inset)
}

/** The diagonals of [rect], clipped to it: the whole area, where the hold's hatch is one edge. */
internal fun DrawScope.drawHatchFill(rect: Rect, color: Color) {
    if (rect.width <= 0f || rect.height <= 0f) return
    val step = HATCH_STEP.toPx()
    clipRect(rect.left, rect.top, rect.right, rect.bottom) {
        var x = rect.left - rect.height
        while (x < rect.right) {
            drawLine(color, Offset(x, rect.bottom), Offset(x + rect.height, rect.top), strokeWidth = 1.dp.toPx())
            x += step
        }
    }
}

/** One block, in its kind's look. */
internal fun DrawScope.drawSchedulingBlock(rect: Rect, style: KindStyle, surface: Color) {
    val corner = CORNER.toPx()
    val round = CornerRadius(corner)
    when (style.look) {
        BlockLook.SOLID -> drawRoundRect(style.color, rect.topLeft, rect.size, round)
        BlockLook.HOLD -> {
            drawRoundRect(style.color.holdFill(awaiting = true), rect.topLeft, rect.size, round)
            drawHold(rect, style.color, corner, awaiting = true)
        }
        BlockLook.HATCHED -> {
            drawRoundRect(surface, rect.topLeft, rect.size, round)
            drawHatchFill(rect, style.color.copy(alpha = 0.55f))
        }
        BlockLook.OUTLINED -> {
            drawRoundRect(style.color.copy(alpha = 0.18f), rect.topLeft, rect.size, round)
            val half = 0.75.dp.toPx()
            if (rect.width > half * 2 && rect.height > half * 2) {
                drawRoundRect(
                    style.color,
                    Offset(rect.left + half, rect.top + half),
                    Size(rect.width - half * 2, rect.height - half * 2),
                    round,
                    style = Stroke(1.5.dp.toPx()),
                )
            }
        }
        BlockLook.THIS_MEETING -> {
            drawRoundRect(style.color.copy(alpha = 0.55f), rect.topLeft, rect.size, round)
            val half = 1.5.dp.toPx()
            if (rect.width > half * 2 && rect.height > half * 2) {
                drawRoundRect(
                    style.color,
                    Offset(rect.left + half, rect.top + half),
                    Size(rect.width - half * 2, rect.height - half * 2),
                    round,
                    style = Stroke(3.dp.toPx()),
                )
            }
        }
    }
}

/** The faint line at each hour, and a stronger one at each midnight. */
internal fun DrawScope.drawHourLines(geometry: SchedulingGeometry, days: Int, color: Color) {
    for (day in 0 until days) {
        for (hour in 0 until 24) {
            val x = geometry.x(day, hour * 60)
            val strong = hour == 0
            drawLine(
                color.copy(alpha = if (strong) 0.5f else 0.18f),
                Offset(x, 0f),
                Offset(x, size.height),
                strokeWidth = (if (strong) 1.5.dp else 0.5.dp).toPx(),
            )
        }
    }
}

/** The chosen span as one frame across every row, clamped to the days drawn. */
internal fun DrawScope.drawChosenFrame(geometry: SchedulingGeometry, chosen: SchedulingChosen, days: Int, color: Color) {
    val left = geometry.x(chosen.startDay, chosen.startMinutes.toInt())
    val right = minOf(geometry.x(chosen.endDay, chosen.endMinutes.toInt()), geometry.width(days))
    if (right <= left) return
    val stroke = 2.dp.toPx()
    drawRect(color.copy(alpha = 0.10f), Offset(left, 0f), Size(right - left, size.height))
    drawRect(
        color,
        Offset(left + stroke / 2, stroke / 2),
        Size(right - left - stroke, size.height - stroke),
        style = Stroke(stroke),
    )
}

internal val MIN_BLOCK_WIDTH = MIN_BLOCK
