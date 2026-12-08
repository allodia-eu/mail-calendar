// One gesture, one owner.
//
// This is the file the calendar contract's section 6 asks for. Every pointer event on the time grid
// arrives here, and here alone: no pager, no nested scrollables, no transform modifier reading the same
// stream behind our back. The handler decides, pan or zoom, and drives both itself.
//
// Because there is nobody to take the gesture *from*, this consumes freely: a consumed pointer change
// cancels a scrollable's drag, and a cancelled drag never flings, so with several handlers on one
// finger the grid stopped dead wherever the finger left it.
//
// The grid never rests between two days. Whatever ends a gesture, a lift, a cancel, a system dialog,
// the strip lands on the nearest day.
package eu.allodia.mailcal

import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.DecayAnimationSpec
import androidx.compose.animation.core.animateDecay
import androidx.compose.animation.core.animateTo
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.util.VelocityTracker
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.abs

/**
 * What the finger turned out to be. Decided once, on the first movement that means anything, or on
 * the finger *not* moving for long enough, which is [GestureMode.DRAG].
 *
 * The long press has to be part of this enum rather than a `detectDragGesturesAfterLongPress`
 * alongside it, and that is §6 again in a new costume: two handlers reading one finger is the
 * arrangement this file was written to delete, and a long-press detector is a handler.
 */
private enum class GestureMode { UNDECIDED, PAN_DAYS, PAN_HOURS, ZOOM, DRAG }

/**
 * How far apart two fingers must be **on an axis** before that axis's scale means anything.
 *
 * This is what keeps the axes independent without forbidding diagonals. Fingers spread purely
 * sideways sit at almost the same height, so their vertical spread is a few noisy pixels, and
 * dividing by it would produce a wild factor and lurch the hours about while the user was only asking
 * for more days. Below this, an axis reports "no change" rather than a number it cannot know.
 *
 * Spread them at an angle, though, and *both* spreads are real, so both axes zoom, each by its own.
 */
private const val MIN_SPREAD_PX = 48f

/**
 * How far the fingers' spread must **change** before the gesture is a pinch and not a two-finger
 * swipe.
 *
 * Two fingers 200px apart that wobble by one pixel give a scale of 1.005, which is not 1. Without a
 * slop, *any* two-finger contact read as a pinch.
 */
private const val PINCH_SLOP_PX = 10f

/** Whether the fingers have spread or closed enough, on some axis, to mean a pinch and not a swipe. */
internal fun beginsPinch(startSpread: Offset, spread: Offset): Boolean =
    abs(spread.x - startSpread.x) > PINCH_SLOP_PX || abs(spread.y - startSpread.y) > PINCH_SLOP_PX

/** The fingers' distance apart on each axis. */
internal fun spreadOf(a: Offset, b: Offset): Offset = Offset(abs(a.x - b.x), abs(a.y - b.y))

/** One axis's scale, or exactly `1` when the fingers are too close together on it to know. */
internal fun axisScale(before: Float, after: Float): Float =
    if (before < MIN_SPREAD_PX || after < MIN_SPREAD_PX) 1f else after / before

/**
 * The press-and-hold window, measured off the **pointer clock** rather than restarted per event: a
 * real finger is never still, it jitters within the slop every frame, and a timeout re-armed on each
 * of those events would never fire at all.
 *
 * It closes one of two ways, and both are a hold. A timeout catches the window running out in
 * silence. An event catches it running out under a steady stream: some touchscreens report a resting
 * finger every frame (its contact size changes while its position does not), and Compose's pointer
 * timeout fires only after 8ms without an event, so under such a stream the timeout never fires and
 * the event that uses up the window has to start the hold itself.
 */
internal class HoldWindow(private var remaining: Long, private var lastAt: Long) {
    /** Still waiting to see whether the finger is a hold. */
    val open: Boolean get() = remaining > 0

    /** How long the timeout may wait for the next event. */
    val left: Long get() = remaining

    /** The window ran out in silence, or the gesture stopped being a candidate. */
    fun close() {
        remaining = 0
    }

    /** Moves the window to an event at [now]; `true` when this event used up what was left of it. */
    fun elapse(now: Long): Boolean {
        if (!open) return false
        remaining -= (now - lastAt).coerceAtLeast(0L)
        lastAt = now
        return !open
    }
}

/**
 * Every animation the grid runs, the hours' fling, the days' coast, and the landing on a day.
 *
 * All of them run in **their own job**, and this is not a detail. `animateTo` on a scroll takes a
 * mutex the next touch preempts, and a preempted animation throws `CancellationException`. Awaited
 * inline in the gesture loop, that exception tore the loop down and the grid stopped settling for the
 * rest of the session. Launched separately, a cancellation stays inside the animation: the loop lives,
 * and the next gesture simply starts a new one.
 *
 * [onRest] is told each time the strip has landed on a day.
 */
internal class CalendarSurfaceDriver(
    private val state: CalendarSurfaceState,
    private val scope: CoroutineScope,
    private val decay: DecayAnimationSpec<Float>,
    private val onRest: () -> Unit = {},
) {
    private var job: Job? = null

    /** A finger on the glass stops whatever the grid was doing. */
    fun stop() {
        job?.cancel()
        job = null
    }

    /** Coasts the hours to a stop. [velocity] is the finger's, in px/s. */
    fun flingHours(velocity: Float, m: SurfaceMetrics) = animate {
        decayHours(velocity, m)
        if (!state.restsOnDay(m)) landOnNearestDay(m)
    }

    /**
     * Coasts the days to a stop, through the weeks and past them, and lands on the day it ended
     * nearest. A flick decides nothing up front: it adds speed to a strip that coasts, so there is no
     * target for a later flick to disagree with and none is ever swallowed.
     */
    fun flingDays(velocity: Float, m: SurfaceMetrics) = animate {
        decayDays(velocity, m)
        landOnNearestDay(m)
    }

    /** Brings the strip to rest on the nearest day: whatever ended the gesture. */
    fun settleDay(m: SurfaceMetrics) = animate { landOnNearestDay(m) }

    private suspend fun decayHours(velocity: Float, m: SurfaceMetrics) {
        // The content moves opposite the finger: flick up, the day scrolls down.
        AnimationState(initialValue = state.scrollY, initialVelocity = -velocity)
            .animateDecay(decay) {
                state.scrollTo(value, m)
                // Off the end of the day: stop, rather than glide on against a wall.
                if (value != state.scrollY) cancelAnimation()
            }
    }

    private suspend fun decayDays(velocity: Float, m: SurfaceMetrics) {
        var last = 0f
        // Driven by the distance travelled rather than by a position, so the strip never loses
        // precision to a large week index.
        AnimationState(initialValue = 0f, initialVelocity = -velocity).animateDecay(decay) {
            state.stripBy(value - last, m)
            last = value
        }
    }

    private suspend fun landOnNearestDay(m: SurfaceMetrics) {
        if (m.dayWidth <= 0f) return
        val target = state.nearestDay(m)
        val distance = (target - state.dayPosition(m.dayViewport)) * m.dayWidth
        if (abs(distance) > 0f) {
            var last = 0f
            AnimationState(initialValue = 0f).animateTo(distance, snapSpec()) {
                state.stripBy(value - last, m)
                last = value
            }
        }
        // Land exactly: a column resting a third of a pixel out is a column resting out.
        state.landOnDay(target, m)
        CalendarTrace.landed()
        onRest()
    }

    /**
     * Runs one animation, in its own job.
     *
     * **The helpers above must never call each other through this.** A landing that settled by
     * calling the public [settleDay] would re-enter here, and [stop] would cancel the very job it
     * was running in, the grid killing its own settle. Chaining happens between the private `suspend`
     * functions, inside one job.
     */
    private fun animate(block: suspend () -> Unit) {
        stop()
        job = scope.launch {
            // A preempted animation throws, and that is normal, the user grabbed the grid. It must
            // not escape into the gesture loop.
            runCatching { block() }
        }
    }
}

/**
 * The whole pointer contract of the time grid.
 *
 * [viewport] is read fresh on every event rather than captured: a pinch changes the zoom, which
 * changes every bound the pan clamps against, mid-gesture.
 */
@Suppress("LongMethod", "CyclomaticComplexMethod", "LongParameterList")
internal suspend fun PointerInputScope.calendarSurfaceGestures(
    state: CalendarSurfaceState,
    driver: CalendarSurfaceDriver,
    viewport: () -> SurfaceViewport,
    onZoomSettled: () -> Unit,
    onTap: (Offset) -> Unit,
    /** A press-and-hold landed: what does it mean here, if anything? */
    dragAt: (Offset) -> CalendarDragState?,
    /** The finger lifted on a drag. */
    onDrop: (CalendarDragState) -> Unit,
) {
    val slop = viewConfiguration.touchSlop
    val longPress = viewConfiguration.longPressTimeoutMillis
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        driver.stop()

        val tracker = VelocityTracker()
        tracker.addPosition(down.uptimeMillis, down.position)

        var mode = GestureMode.UNDECIDED
        var travel = Offset.Zero
        var centroid = down.position
        var pointers = 1
        var spreadStart: Offset? = null
        var landed = false
        val window = HoldWindow(longPress, down.uptimeMillis)

        // A press-and-hold landed: if it means something here, the finger now carries it.
        fun hold() {
            dragAt(centroid)?.let {
                mode = GestureMode.DRAG
                state.beginDrag(it)
            }
        }

        try {
            while (true) {
                val waiting = mode == GestureMode.UNDECIDED && window.open
                val event =
                    if (waiting) withTimeoutOrNull(window.left) { awaitPointerEvent() } else awaitPointerEvent()
                if (event == null) {
                    // The window elapsed in silence: a press-and-hold.
                    window.close()
                    hold()
                    continue
                }
                val pressed = event.changes.filter { it.pressed }
                if (pressed.isEmpty()) break
                // The window ran out under a stream of events, before this one's movement counts.
                // Two fingers are never a hold, below.
                if (waiting && window.elapse(pressed[0].uptimeMillis) && pressed.size == 1) hold()

                val metrics = state.metrics(viewport())

                // A pinch, once the fingers have genuinely spread. Two fingers merely travelling together
                // are a SWIPE, and reading them as a zoom is how the swipe got stolen.
                //
                // A drag already in flight owns the gesture outright: a second finger arriving on top
                // of a block the user is holding is a hand steadying itself, not a request to zoom.
                if (pressed.size >= 2 && mode != GestureMode.ZOOM && mode != GestureMode.DRAG) {
                    // Two fingers are never a press-and-hold, whatever they do next.
                    window.close()
                    val spread = spreadOf(pressed[0].position, pressed[1].position)
                    val start = spreadStart ?: spread.also { spreadStart = it }
                    if (beginsPinch(start, spread)) {
                        mode = GestureMode.ZOOM
                        // Pin the width the labels are shaped against, for as long as the fingers are
                        // down. A pinch moves the column width every frame, and a moving width is a
                        // shaper cache that misses every frame.
                        state.beginZoom(metrics)
                    }
                } else if (pressed.size < 2) {
                    spreadStart = null
                }

                if (mode == GestureMode.ZOOM && pressed.size >= 2) {
                    zoom(pressed[0], pressed[1], state, metrics, viewport)
                    pressed.forEach { it.consume() }
                    continue
                }

                // The centroid, so adding or lifting a finger mid-drag does not lurch the grid: on the
                // frame the pointer count changes there is no delta at all, and the next one measures
                // from the new middle rather than jumping to it.
                val sum = pressed.fold(Offset.Zero) { acc, it -> acc + it.position }
                val next = sum / pressed.size.toFloat()
                val delta = if (pressed.size == pointers) next - centroid else Offset.Zero
                centroid = next
                pointers = pressed.size
                tracker.addPosition(pressed[0].uptimeMillis, centroid)

                if (mode == GestureMode.UNDECIDED) {
                    travel += delta
                    // One axis, decided once. The hours and the days are separate scrolls to the user's
                    // hand, and a drag that did both at once would turn the week while they were reading
                    // down a day.
                    if (abs(travel.x) > slop || abs(travel.y) > slop) {
                        // Deciding the mode is what ends the hold's candidacy: `waiting` is gated on
                        // `UNDECIDED`, so from here the window is never consulted again and needs no
                        // closing.
                        mode = if (abs(travel.x) > abs(travel.y)) {
                            GestureMode.PAN_DAYS
                        } else {
                            GestureMode.PAN_HOURS
                        }
                    }
                }
                when (mode) {
                    GestureMode.PAN_DAYS -> state.panX(delta.x, metrics)
                    GestureMode.PAN_HOURS -> state.panY(delta.y, metrics)
                    // The grid does not move under a drag: the block follows the finger and the
                    // days stay exactly where the user could see them when they picked it up.
                    GestureMode.DRAG -> dragTo(centroid, state, metrics)
                    else -> Unit
                }
                if (mode != GestureMode.UNDECIDED) pressed.forEach { it.consume() }
            }

            val metrics = state.metrics(viewport())
            val velocity = tracker.calculateVelocity()
            CalendarTrace.gesture(
                when (mode) {
                    GestureMode.ZOOM -> "zoom"
                    GestureMode.PAN_DAYS -> "days"
                    GestureMode.PAN_HOURS -> "hours"
                    GestureMode.DRAG -> "drag"
                    GestureMode.UNDECIDED -> "tap"
                },
            )
            when (mode) {
                GestureMode.ZOOM -> {
                    onZoomSettled()
                    // The columns just changed width: the strip lands on the nearest day of the new
                    // ones.
                    driver.settleDay(state.metrics(viewport()))
                }
                GestureMode.PAN_HOURS -> driver.flingHours(velocity.y, metrics)
                GestureMode.PAN_DAYS -> driver.flingDays(velocity.x, metrics)
                // A drop writes only if it actually moved something: a hold that went nowhere on an
                // existing event is a hold, not an edit, and sending a zero-delta patch would spend a
                // network round-trip and a revision to change nothing.
                GestureMode.DRAG -> {
                    state.endDrag()?.takeIf { it.movesAnything() }?.let(onDrop)
                    landIfBetweenDays(state, driver, metrics)
                }
                // Never moved: a tap.
                GestureMode.UNDECIDED -> {
                    onTap(down.position)
                    landIfBetweenDays(state, driver, metrics)
                }
            }
            landed = true
        } finally {
            // **The grid never rests between two days.** If the gesture was cancelled rather than
            // released, a system dialog, the pointer filter torn down mid-drag, none of the above ran,
            // and the strip could sit half a column out for as long as the user looked at it. The
            // landing runs on the surface's own scope, not this cancelled one, or it would die with
            // the gesture that needed it.
            if (!landed) {
                // A cancelled drag writes nothing. It must still be *cleared*, or the preview stays
                // painted over the grid with no finger anywhere near it.
                state.cancelDrag()
                driver.settleDay(state.metrics(viewport()))
            }
        }
    }
}

/** A gesture that moved nothing sideways may still have interrupted a landing: finish it. */
private fun landIfBetweenDays(
    state: CalendarSurfaceState,
    driver: CalendarSurfaceDriver,
    m: SurfaceMetrics,
) {
    if (!state.restsOnDay(m)) driver.settleDay(m)
}

/** One frame of a drag: re-aim it at wherever the finger is now, in the core's own geometry. */
private fun dragTo(at: Offset, state: CalendarSurfaceState, m: SurfaceMetrics) {
    val week = state.drag?.week ?: return
    val point = m.contentPoint(at, state.weekLeft(week, m), state.scrollY)
    state.dragTo(m.columnAt(point.x), m.minuteAt(point.y), m.rawMinuteAt(point.y), DAYS_IN_WEEK)
}

/**
 * One frame of a pinch, both axes, each by its own component of the spread.
 *
 * The focal point is handed to the state in **content** coordinates (past the hour ruler, below the
 * banner), which is the frame the scroll offsets live in.
 */
private fun zoom(
    a: PointerInputChange,
    b: PointerInputChange,
    state: CalendarSurfaceState,
    metrics: SurfaceMetrics,
    viewport: () -> SurfaceViewport,
) {
    val x = axisScale(
        abs(a.previousPosition.x - b.previousPosition.x),
        abs(a.position.x - b.position.x),
    )
    val y = axisScale(
        abs(a.previousPosition.y - b.previousPosition.y),
        abs(a.position.y - b.position.y),
    )
    if (x == 1f && y == 1f) return
    state.pinch(
        xScale = x,
        yScale = y,
        focusX = (a.position.x + b.position.x) / 2f - metrics.gutter,
        focusY = (a.position.y + b.position.y) / 2f - metrics.contentTop,
        viewport = viewport(),
    )
}
