// Where the grid is, how big it is, and what a gesture does to it: one owner, one place.
//
// The grid is not a pager over a scroll. **The days are one continuous strip**: an anchor week plus an
// offset into it, so a pan runs straight through a week boundary and the grid comes to rest on a day,
// at every zoom and for every input (docs/calendar.md section 6). This class is the whole navigation
// model of the time grid, the scroll offsets, the zoom and the strip, and the gesture layer is a thin
// thing that decides pan vs. zoom and calls exactly one of these. It is a plain class rather than a
// knot of `remember`s so the state machine is unit-testable without composing anything (cf.
// CalendarPager, SwipeUndoController).
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import java.time.LocalDate
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.roundToInt

/**
 * The chrome around the grid, in pixels, everything a zoom cannot change.
 *
 * [lanes] is the **true** lane count the core stacked the all-day bands into, taken across every week
 * the strip is showing, not the number the banner shows: the cap is applied here, against the banner's
 * own expanded state. One count for the whole surface, because the hour ruler is pinned: the grid's
 * `00:00` is where the ruler's is, so a seam with a three-lane week on one side and an empty one on the
 * other must still have a single content top.
 */
internal data class SurfaceViewport(
    val width: Float,
    val height: Float,
    val gutter: Float,
    val headerHeight: Float,
    val laneHeight: Float,
    val dividerHeight: Float,
    val lanes: Int,
) {
    /** The width the day columns scroll through: the surface, less the hour ruler. */
    val dayViewport: Float get() = (width - gutter).coerceAtLeast(0f)
}

/**
 * The grid's pixel geometry at the current zoom.
 *
 * This is the client half of the contract's first rule: the core says "day 3, minute 545, column 1 of
 * 2" and carries no units at all; everything below is a multiplication. An hour has no height and a
 * day no width until this type says so.
 *
 * A week's stride is [weekWidth], seven day columns and **no gutter**: the hour ruler is not part of a
 * week. It is drawn once, pinned to the left edge, and the days scroll past it.
 */
internal data class SurfaceMetrics(
    val viewport: SurfaceViewport,
    val hourHeight: Float,
    val dayWidth: Float,
    val bannerLanes: Int,
) {
    val width: Float get() = viewport.width
    val height: Float get() = viewport.height
    val gutter: Float get() = viewport.gutter

    /** The width the day columns are scrolled inside, the surface, less the hour ruler. */
    val dayViewport: Float get() = viewport.dayViewport

    /** A week is seven day columns: the unit the strip is indexed and the core is queried in. */
    val weekWidth: Float get() = dayWidth * DAYS_IN_WEEK
    val gridHeight: Float get() = hourHeight * HOURS_IN_DAY

    val bannerHeight: Float get() = viewport.laneHeight * bannerLanes
    val contentTop: Float get() = viewport.headerHeight + bannerHeight + viewport.dividerHeight
    val contentHeight: Float get() = (height - contentTop).coerceAtLeast(0f)

    val maxScrollY: Float get() = (gridHeight - contentHeight).coerceAtLeast(0f)
}

/**
 * The whole state of the time grid: where it is scrolled, how far it is zoomed, and where the strip is.
 *
 * Both zoom axes are **fractional**. A pinch is continuous, and rounding mid-gesture makes the grid
 * jump between whole hours (or whole columns) instead of tracking the fingers, the difference
 * between "buttery" and "broken". Only the settled values are whole, and only those are persisted.
 */
internal class CalendarSurfaceState(
    visibleHours: Int,
    visibleDays: Int,
) {
    /** The two zoom axes, and the rules about where they stop. */
    val zoom = CalendarZoom(visibleHours, visibleDays)

    /** How far down the day the grid is scrolled, in pixels. */
    var scrollY by mutableFloatStateOf(0f)
        private set

    /**
     * The week the strip is indexed from, counted from the origin: the one whose first day [stripX] is
     * measured against, and the page whose data the grid is centred on.
     *
     * Bookkeeping, not a position: the user is not "on" a week any more than a scrolled list is "on" a
     * row. It names the page to pull and cache, and it moves only when the strip's left edge crosses a
     * week boundary ([rebase]).
     */
    var week by mutableIntStateOf(0)
        private set

    /**
     * How far into [week] the strip is scrolled: the pixels between that week's first day and the left
     * edge of the day viewport, always in `[0, weekWidth)`.
     *
     * Non-zero at rest is the normal case. The ruler is pinned, so a grid showing Wednesday to Tuesday
     * across a week boundary is a coherent frame. Keeping the offset inside its anchor week, by moving
     * the anchor, keeps it precise however many weeks the user scrolls.
     */
    var stripX by mutableFloatStateOf(0f)
        private set

    /** Whether the all-day banner is showing every lane, or capped at three with a per-day "+N". */
    var bannerExpanded by mutableStateOf(false)
        private set

    /**
     * The column width the labels are **shaped** against, frozen for the length of a pinch, and `0`
     * when no pinch is in flight.
     *
     * Measured, on a real diary: a pinch's draw cost **3.4× a swipe's** (1709µs against 496µs) while
     * drawing *half* as many blocks. Backwards, and the reason is the one thing a zoom genuinely does
     * change. During a swipe the column width is constant, so every text measurement hits the shaper's
     * cache and costs nothing. During a pinch it changes every frame, the cache key changes with it,
     * and every visible label is re-shaped from scratch, sixty times a second, in the gesture the
     * whole grid is judged on. Bucketing the width only delays the miss; it does not stop it.
     *
     * So the shaping width simply **stops moving** while the fingers are down. The block's rectangle
     * scales every frame, as it must, it is the *text layout* inside it that is held, and the text is
     * clipped to the live rectangle regardless. The cost is that a title ellipsises against the width
     * the block had when the pinch began, which is invisible: nobody reads a label while it is moving.
     * It re-shapes when the fingers lift.
     */
    var shapedDayWidth by mutableFloatStateOf(0f)
        private set

    /**
     * The drag in flight, a block being moved or resized, or a slot being drawn out, or `null`.
     *
     * It lives here, beside the scroll offsets, for the same reason they do: the gesture owner is
     * the only thing that writes it and the renderer is the only thing that reads it, and a second
     * place to keep "what is the finger doing" is a second thing that can disagree with the first.
     */
    var drag by mutableStateOf<CalendarDragState?>(null)
        private set

    /** The fingers went down: pin the shaping width where it is. */
    fun beginZoom(m: SurfaceMetrics) {
        shapedDayWidth = m.dayWidth
    }

    // ---- Dragging --------------------------------------------------------------------------------

    /** A press-and-hold landed on something: the drag begins. */
    fun beginDrag(drag: CalendarDragState) {
        this.drag = drag
    }

    /** The finger moved: re-aim the drag, clamped so its preview stays on the week it began in. */
    fun dragTo(day: Int, minute: Int, rawMinute: Int, columns: Int) {
        drag = drag?.movedTo(day, minute, rawMinute)?.clampedTo(columns)
    }

    /** The finger lifted: hand back the settled drag (if any) and clear it. */
    fun endDrag(): CalendarDragState? = drag.also { drag = null }

    /** The gesture was cancelled, a dialog, a torn-down filter. Nothing is written. */
    fun cancelDrag() {
        drag = null
    }

    /** The pixel geometry the current zoom implies, inside [viewport]. */
    fun metrics(viewport: SurfaceViewport): SurfaceMetrics = SurfaceMetrics(
        viewport = viewport,
        // The whole surface height over the horizon, so "show me 12 hours" means the same span on a
        // phone and on a tablet, the cells just get bigger.
        hourHeight = zoom.hourHeight(viewport.height),
        dayWidth = zoom.dayWidth(viewport.dayViewport),
        bannerLanes = allDayBannerLanes(viewport.lanes, bannerExpanded),
    )

    // ---- The strip -------------------------------------------------------------------------------

    /**
     * Where the strip's left edge is, in days from the origin week's first day, fractional.
     *
     * The unit an animation should think in: a pixel means something different at every zoom. Whole
     * values are the places the strip rests.
     */
    fun dayPosition(dayViewport: Float): Float {
        val dayWidth = zoom.dayWidth(dayViewport)
        return week * DAYS_IN_WEEK + if (dayWidth > 0f) stripX / dayWidth else 0f
    }

    /**
     * The day the strip would come to rest on from here: the nearest column edge, at every zoom.
     *
     * Never a week, and never wherever the pixels happened to stop. A day is the smallest unit that
     * puts a column edge against the grid's left edge, so it is the least the grid can move and still
     * look deliberate: at most half a column, which reads as settling rather than as being overruled.
     * It needs no threshold and no judgement about whether a gesture has ended.
     */
    fun nearestDay(m: SurfaceMetrics): Int =
        week * DAYS_IN_WEEK + if (m.dayWidth > 0f) (stripX / m.dayWidth).roundToInt() else 0

    /** Whether the strip is on a column edge already, within half a pixel. */
    fun restsOnDay(m: SurfaceMetrics): Boolean {
        if (m.dayWidth <= 0f) return true
        val days = stripX / m.dayWidth
        return abs(days - days.roundToInt()) * m.dayWidth < REST_PX
    }

    /** Where [week]'s first day sits in the day viewport (negative once it has scrolled off left). */
    fun weekLeft(week: Int, m: SurfaceMetrics): Float = (week - this.week) * m.weekWidth - stripX

    /** The week that the surface-space x falls in: the anchor, or the one after it across a seam. */
    fun weekAt(x: Float, m: SurfaceMetrics): Int =
        if (m.weekWidth <= 0f) week else week + floor((x - m.gutter + stripX) / m.weekWidth).toInt()

    /**
     * Whether the strip is showing any of the week *after* its anchor, that is, straddling a seam.
     *
     * Which is what decides the banner's height and which pages are drawn and spoken: at rest on a
     * week boundary it is false and the grid is one week.
     */
    fun secondWeekVisible(dayViewport: Float): Boolean {
        val weekWidth = zoom.dayWidth(dayViewport) * DAYS_IN_WEEK
        return weekWidth > 0f && stripX + dayViewport > weekWidth + REST_PX
    }

    /**
     * The days on screen, as [packShown] holds them: the first, counted from the origin week's first
     * day, and how many. A column counts from its first visible pixel, so mid-scroll that is one more
     * than fits.
     */
    fun shownDays(dayViewport: Float): Long {
        val dayWidth = zoom.dayWidth(dayViewport)
        if (dayWidth <= 0f) return packShown(0, 0)
        val first = floor(stripX / dayWidth + DAY_EDGE_TOLERANCE).toInt()
        val last = floor((stripX + dayViewport - 1f) / dayWidth).toInt().coerceAtLeast(first)
        return packShown(week * DAYS_IN_WEEK + first, last - first + 1)
    }

    /** Moves the strip by [dx] pixels of finger travel: left brings on later days. */
    fun panX(dx: Float, m: SurfaceMetrics) = stripBy(-dx, m)

    /** Moves the strip by [dx] pixels in the direction of later days. */
    fun stripBy(dx: Float, m: SurfaceMetrics) {
        stripX += dx
        rebase(m)
    }

    /** Puts the strip exactly on [day], counted from the origin week's first day: the one landing. */
    fun landOnDay(day: Int, m: SurfaceMetrics) {
        if (m.weekWidth <= 0f) return
        week = Math.floorDiv(day, DAYS_IN_WEEK)
        stripX = Math.floorMod(day, DAYS_IN_WEEK) * m.dayWidth
    }

    /** Frames the strip on [column] of the anchor week: how the grid opens and how it comes home. */
    fun frameColumn(column: Int, m: SurfaceMetrics) {
        stripX = m.dayWidth * column
        rebase(m)
    }

    /** Drops the strip back to the origin week's first day: a view switch, or "back to today". */
    fun resetWeek() {
        week = 0
        stripX = 0f
    }

    /**
     * Keeps [stripX] inside its anchor week by moving the anchor, the strip's only discontinuity and
     * one nothing can see: a week is added to [week] and its width taken off [stripX], which leaves
     * every day at exactly the same pixel, because `(k - week) * weekWidth - stripX` cancels.
     */
    private fun rebase(m: SurfaceMetrics) {
        val width = m.weekWidth
        if (width <= 0f || (stripX >= 0f && stripX < width)) return
        var weeks = floor(stripX / width).toInt()
        var offset = stripX - weeks * width
        // Rounding can leave the remainder on the far side of its own week.
        if (offset >= width) {
            offset -= width
            weeks += 1
        } else if (offset < 0f) {
            offset += width
            weeks -= 1
        }
        week += weeks
        stripX = offset
    }

    // ---- Panning ---------------------------------------------------------------------------------

    /** Scrolls the hours. [dy] is the finger's movement: down reveals earlier hours. */
    fun panY(dy: Float, m: SurfaceMetrics) {
        scrollY = (scrollY - dy).coerceIn(0f, m.maxScrollY)
    }

    // ---- Zooming ---------------------------------------------------------------------------------

    /**
     * One frame of a pinch: both axes, each by its own component of the spread.
     *
     * [focusX] and [focusY] are the fingers' midpoint **relative to the content viewport**, the day
     * strip's left edge and the grid's top. Anchoring on them is what keeps the content under the
     * fingers still; without it the offset stays fixed in *pixels* while the scale changes, so the
     * same offset maps to a different time and the grid slides out from under the user's hand.
     *
     * Each axis is corrected by **the factor its zoom actually applied**, not the one it was asked
     * for. At a clamp that is `1`, and correcting by the requested factor there would drag the grid
     * on every further frame of a pinch that has nowhere left to go, and let an exhausted hour axis
     * drag the day axis to a halt mid-diagonal.
     *
     * The day axis has no bound of its own: a pinch that pulls the focus back past the anchor week's
     * first day simply re-anchors on the week before. And it does not pan: the fingers' midpoint
     * travelling across the glass moves nothing.
     */
    fun pinch(xScale: Float, yScale: Float, focusX: Float, focusY: Float, viewport: SurfaceViewport) {
        val hours = zoom.pinchVertical(yScale)
        if (hours != 1f) scrollY = focalPreservingScroll(scrollY, focusY, hours)
        val days = zoom.pinchHorizontal(xScale)
        if (days != 1f) stripX = (stripX + focusX) * days - focusX
        // The zoom just moved the week's width and the hour's height.
        clampScroll(metrics(viewport))
    }

    /**
     * Snaps the day axis to the zoom level the pinch settled on, and returns that level.
     *
     * The snap itself, and the reason it is to the settled *level's* columns rather than to the
     * rounded count, lives in [CalendarZoom.settleDays]. All this adds is the re-anchor: the columns
     * just changed width, so the offset means a different day than it did.
     */
    fun settleZoom(viewport: SurfaceViewport): CalendarMode {
        // The left-edge day is pinned: the offset is carried over in days, not in pixels, so the snap
        // changes how wide the days are and moves none of them.
        val before = zoom.dayWidth(viewport.dayViewport)
        zoom.settleDays()
        val after = zoom.dayWidth(viewport.dayViewport)
        if (before > 0f) stripX *= after / before
        clampScroll(metrics(viewport))
        // The fingers are up: the labels may re-shape against the width they actually have.
        shapedDayWidth = 0f
        return modeForColumns(zoom.settledDays())
    }

    /** The whole-hour horizon to persist once the fingers lift. */
    fun settledHours(): Int = zoom.settledHours()

    // ---- Everything else -------------------------------------------------------------------------

    fun toggleBanner() {
        bannerExpanded = !bannerExpanded
    }

    /** Re-seeds the horizon (on load, or when the settings screen changes it). */
    fun resetHours(hours: Int) = zoom.resetHours(hours)

    /** Re-seeds the day axis (on load, or when a shape is picked from the menu). */
    fun resetDays(days: Int) = zoom.resetDays(days)

    fun scrollTo(y: Float, m: SurfaceMetrics) {
        scrollY = y.coerceIn(0f, m.maxScrollY)
    }

    /**
     * Puts the grid back inside its bounds, after a zoom or a change of banner height.
     *
     * Called after every composition, not only from a pinch: the vertical bound moves with no finger on
     * the glass. The horizontal axis has nothing to clamp to, the strip runs on, so all it needs is its
     * anchor kept honest after a zoom changed the week's width.
     */
    fun clampScroll(m: SurfaceMetrics) {
        scrollY = scrollY.coerceIn(0f, m.maxScrollY)
        rebase(m)
    }
}

/** Within this many pixels of a column edge the strip counts as resting on it. */
private const val REST_PX = 0.5f

/** A column edge a hair short of whole, in days, still counts as that edge. */
private const val DAY_EDGE_TOLERANCE = 0.001f

/** How many bits [packShown] gives the count. */
private const val SHOWN_COUNT_BITS = 8

/** The first day on screen (from the origin week's first day) and how many, in one `Long`. */
internal fun packShown(first: Int, count: Int): Long =
    (first.toLong() shl SHOWN_COUNT_BITS) or count.toLong()

internal fun shownFirst(shown: Long): Int = (shown shr SHOWN_COUNT_BITS).toInt()

internal fun shownCount(shown: Long): Int = (shown and ((1L shl SHOWN_COUNT_BITS) - 1)).toInt()

/** The date of [day], counted from the origin week's first day, given the date each week starts on. */
internal fun dateOfDay(day: Int, anchorFor: (week: Int) -> LocalDate): LocalDate =
    anchorFor(Math.floorDiv(day, DAYS_IN_WEEK)).plusDays(Math.floorMod(day, DAYS_IN_WEEK).toLong())

// ---- The multiplication -------------------------------------------------------------------------
//
// This is the client's *whole* contribution to layout, and the only thing about it that can be wrong.
// The core solves the grid in units that carry no pixels at all, a day **index**, a wall-clock
// **minute**, a column **fraction**, and the three functions below turn those into rectangles. Swap
// `column` for `columns`, or forget to offset by the day, and every block still renders perfectly
// plausibly, in the wrong place.
//
// They are shared by the renderer **and** by the accessibility overlay, deliberately. Two copies of
// this arithmetic would be two chances to disagree, and a screen reader announcing an event somewhere
// other than where it is drawn is a bug nobody would ever see.

/** A block's rectangle, in its own week's content coordinates, before the scroll and the strip offset. */
internal fun SurfaceMetrics.blockRect(block: BlockPaint): Rect {
    val columnWidth = dayWidth / block.columns
    val left = dayWidth * block.day + columnWidth * block.column
    val top = hourHeight * (block.startMinutes / 60f)
    return Rect(
        left = left,
        top = top,
        right = left + columnWidth,
        bottom = top + hourHeight * (block.minutes / 60f),
    )
}

/** An all-day bar's rectangle, in its week's banner coordinates. */
internal fun SurfaceMetrics.bandRect(span: BandSpan): Rect {
    val left = dayWidth * span.day
    val top = viewport.laneHeight * span.lane
    return Rect(
        left = left,
        top = top,
        right = left + dayWidth * span.days,
        bottom = top + viewport.laneHeight,
    )
}

/** A "+N" chip's rectangle: one column wide, in the row the last visible lane gave up. */
internal fun SurfaceMetrics.moreRect(day: Int, lane: Int): Rect =
    bandRect(BandSpan(day = day, days = 1, lane = lane))

/**
 * The scroll offset that keeps whatever was under [focus] exactly under [focus], after the content
 * has been scaled by [factor].
 *
 * The content point under the fingers sits at `scroll + focus` pixels along the content. Scaling
 * moves it to `(scroll + focus) * factor`; putting it back under the same finger means scrolling to
 * that, less the finger's own offset in the viewport. The hours anchor by exactly this, bounded at the
 * top of the day.
 */
internal fun focalPreservingScroll(scroll: Float, focus: Float, factor: Float): Float =
    ((scroll + focus) * factor - focus).coerceAtLeast(0f)
