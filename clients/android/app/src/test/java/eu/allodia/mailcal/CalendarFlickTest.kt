// Fast flicks, against a grid that is still moving.
//
// **This is the file that would have caught the swallowed swipe, and no other kind of test could
// have.** The bug needed a gesture to arrive while the *previous gesture's animation was still
// running*, and every synthetic swipe a script can inject over adb politely waits for the grid to
// settle first. It reproduced only in a hand, moving fast.
//
// So the clock is taken away from Compose (`autoAdvance = false`) and handed to the test, and the next
// flick is delivered ONE FRAME after the last one, with the coast still running, which is precisely
// the state that used to eat it. That makes a gesture/animation race a deterministic, millisecond-exact
// JVM test that gates every PR.
//
// The days are one strip, so a flick banks nothing: it adds speed to a coast, and the landing is the
// day the coast ends nearest. What these tests pin is that none is swallowed, that a reversal reverses
// at once, and that the grid never comes to rest between two days.
package eu.allodia.mailcal

import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.swipeRight
import java.time.LocalDate
import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import uniffi.mailcal_bindings.CalendarPage
import uniffi.mailcal_bindings.GridDay
import uniffi.mailcal_bindings.Swatch

/** A Monday. Every page below is the seven days from its own anchor, so a week is a real week. */
private val ANCHOR: LocalDate = LocalDate.of(2026, 7, 6)
private val TODAY: LocalDate = LocalDate.of(2026, 7, 6)

/** One frame at 60Hz, the smallest slice of time a flick can be separated from the last one by. */
private const val ONE_FRAME_MS = 16L

/** Any calendar swatch: these tests assert on gestures, not on which colour a slot wears. */
private val TEST_SWATCH = Swatch("#2f6fa8", "#ffffff", "#245782")

@RunWith(RobolectricTestRunner::class)
class CalendarFlickTest {
    @get:Rule val compose = createComposeRule()

    /** Bumped to ask the grid to re-frame itself, as "Today" and the shape menu do. */
    private val token = androidx.compose.runtime.mutableIntStateOf(0)

    private fun weekPage(from: LocalDate) = CalendarPage(
        days = (0..6).map { GridDay(from.plusDays(it.toLong()).toString()) },
        timed = emptyList(),
        allDay = emptyList(),
        allDayLanes = 0u,
        timezone = "Europe/Amsterdam",
        calendars = emptyList(),
        isMaterialized = true,
    )

    private fun grid(state: CalendarSurfaceState, mode: CalendarMode) {
        compose.setContent {
            AppTheme {
                CalendarSurface(
                    state = state,
                    pageFor = { from, _ -> weekPage(from) },
                    anchorFor = { week -> ANCHOR.plusWeeks(week.toLong()) },
                    origin = ANCHOR,
                    calendarVersion = 0,
                    today = TODAY,
                    weekStart = ANCHOR,
                    nowMinutes = 9 * 60,
                    use24Hour = true,
                    locale = Locale.ENGLISH,
                    mode = mode,
                    recentreToken = token.intValue,
                    onZoomSettled = {},
                    onOpenEvent = { },
                    canCreateEvent = false,
                    createSwatch = TEST_SWATCH,
                    onDrop = {},
                )
            }
        }
        compose.mainClock.advanceTimeBy(100) // laid out, framed and drawn once
    }

    /** The width the day columns scroll through. */
    private fun dayViewport(): Float = compose.onRoot().fetchSemanticsNode().size.width.toFloat() -
        with(compose.density) { GUTTER.toPx() }

    /** Where the strip's left edge is, in days from the origin Monday. */
    private fun position(state: CalendarSurfaceState): Float = state.dayPosition(dayViewport())

    private fun flickLeft() = compose.onRoot().performTouchInput {
        swipeLeft(startX = right * 0.8f, endX = right * 0.2f, durationMillis = 50)
    }

    private fun flickRight() = compose.onRoot().performTouchInput {
        swipeRight(startX = right * 0.2f, endX = right * 0.8f, durationMillis = 50)
    }

    /** A slow, deliberate drag: little speed to coast on, so it lands near where the finger left it. */
    private fun dragLeft() = compose.onRoot().performTouchInput {
        swipeLeft(startX = right * 0.9f, endX = right * 0.3f, durationMillis = 800)
    }

    private fun settle() {
        compose.mainClock.autoAdvance = true
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(2_000)
    }

    private fun assertOnADay(state: CalendarSurfaceState) {
        val dayWidth = state.zoom.dayWidth(dayViewport())
        val days = state.stripX / dayWidth
        assertEquals("the grid came to rest between two days", 0f, days - Math.round(days), 0.02f)
    }

    @Test
    fun every_flick_travels_even_while_the_last_one_is_still_coasting() {
        // Measured on a real phone under the old paging: eight fast flicks turned THREE weeks. A flick
        // banks nothing now, so a later one cannot take back what an earlier one won; each must add
        // distance on top of where the strip is.
        val state = CalendarSurfaceState(visibleHours = 12, visibleDays = DAYS_IN_WEEK)
        compose.mainClock.autoAdvance = false
        grid(state, CalendarMode.WEEK)

        var last = position(state)
        repeat(8) { n ->
            flickLeft()
            // ONE frame. The coast is still running when the next finger lands, which is exactly the
            // condition that used to swallow it, and exactly what a script over adb cannot do.
            compose.mainClock.advanceTimeBy(ONE_FRAME_MS)
            val now = position(state)
            assertTrue("flick ${n + 1} was swallowed: $last -> $now", now > last + 1f)
            last = now
        }
        settle()
        assertTrue("eight flicks travelled less than a week: $last", position(state) > 7f)
        assertOnADay(state)
    }

    @Test
    fun a_flick_the_other_way_reverses_at_once() {
        // The direction of a flick is that flick's own finger, never where the strip happens to be
        // sitting while it coasts.
        val state = CalendarSurfaceState(visibleHours = 12, visibleDays = DAYS_IN_WEEK)
        compose.mainClock.autoAdvance = false
        grid(state, CalendarMode.WEEK)

        repeat(4) {
            flickLeft()
            compose.mainClock.advanceTimeBy(ONE_FRAME_MS)
        }
        val before = position(state)
        flickRight()
        compose.mainClock.advanceTimeBy(ONE_FRAME_MS)
        assertTrue("the reversal did not reverse", position(state) < before)
        settle()
        assertOnADay(state)
    }

    @Test
    fun however_hard_it_is_flicked_the_grid_comes_to_rest_on_a_day() {
        val state = CalendarSurfaceState(visibleHours = 12, visibleDays = DAYS_IN_WEEK)
        compose.mainClock.autoAdvance = false
        grid(state, CalendarMode.WEEK)

        repeat(6) {
            flickLeft()
            compose.mainClock.advanceTimeBy(ONE_FRAME_MS)
        }
        flickRight()
        settle()

        assertOnADay(state)
    }

    /** Slow drags toward the future: each must go forward, rest on a day, and move less than the span. */
    private fun assertTheFutureIsReachable(days: Int, mode: CalendarMode) {
        val state = CalendarSurfaceState(visibleHours = 12, visibleDays = days)
        compose.mainClock.autoAdvance = false
        grid(state, mode)
        assertEquals("$days columns: opens on the first day", 0f, position(state), 0.01f)

        val rests = mutableListOf(0)
        repeat(8) {
            dragLeft()
            settle()
            compose.mainClock.autoAdvance = false
            assertOnADay(state)
            rests += Math.round(position(state))
        }
        for ((before, after) in rests.zipWithNext()) {
            assertTrue("$days columns: a drag went nowhere: $rests", after > before)
            assertTrue("$days columns: a drag jumped past the days on screen: $rests", after - before <= days)
        }
        assertTrue("$days columns: never got past the first week: $rests", rests.last() > DAYS_IN_WEEK)
    }

    @Test
    fun in_the_three_day_zoom_the_future_is_reachable_through_the_week_boundary() {
        // THE bug. From Monday to Wednesday, a sideways drag toward the future used to spring back to
        // Monday to Wednesday or jump to a different week, never reaching Thursday to Sunday.
        assertTheFutureIsReachable(3, CalendarMode.THREE_DAY)
    }

    @Test
    fun the_one_day_zoom_is_reachable_through_the_week_boundary() {
        assertTheFutureIsReachable(1, CalendarMode.DAY)
    }

    @Test
    fun the_five_day_zoom_is_reachable_through_the_week_boundary() {
        assertTheFutureIsReachable(5, CalendarMode.WORK_WEEK)
    }

    @Test
    fun a_recentre_during_a_coast_rests_on_the_framed_column() {
        // "Today" or a shape picked from the menu while a fling still coasts: the coast must stop, or it
        // goes on adding to the reframed strip and lands days away.
        val state = CalendarSurfaceState(visibleHours = 12, visibleDays = 3)
        compose.mainClock.autoAdvance = false
        grid(state, CalendarMode.THREE_DAY)

        repeat(3) {
            flickLeft()
            compose.mainClock.advanceTimeBy(ONE_FRAME_MS)
        }
        assertTrue("the flicks went nowhere", position(state) > 1f)
        token.intValue += 1
        compose.mainClock.advanceTimeBy(ONE_FRAME_MS)
        settle()

        assertEquals("the coast carried on past the recentre", 0f, position(state), 0.01f)
        assertOnADay(state)
    }
}
