// The press-and-hold window against the pointer clock.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

private const val LONG_PRESS_MS = 500L

/**
 * A touchscreen that reports a resting finger every frame never leaves Compose's pointer timeout the
 * 8ms of silence it needs, so the event that uses up the window must say so. A Robolectric gesture
 * cannot show this: its clock hands the timeout its silence whatever the event spacing.
 */
class CalendarHoldWindowTest {
    @Test
    fun the_event_that_uses_up_the_window_is_the_hold() {
        val window = HoldWindow(LONG_PRESS_MS, 1_000L)
        // A report every 8ms, as a 120Hz panel sends for a finger that is not moving.
        val closedAt = (1..100).map { 1_000L + it * 8L }.first { window.elapse(it) }

        assertEquals("the hold came at the first report past the window", 1_504L, closedAt)
        assertFalse(window.open)
    }

    @Test
    fun only_one_event_closes_the_window() {
        val window = HoldWindow(LONG_PRESS_MS, 0L)
        assertTrue(window.elapse(LONG_PRESS_MS))

        assertFalse("a second hold was reported", window.elapse(LONG_PRESS_MS + 8L))
    }

    @Test
    fun a_window_closed_by_a_timeout_or_a_second_finger_reports_no_hold_on_the_next_event() {
        val window = HoldWindow(LONG_PRESS_MS, 0L)
        window.close()

        assertFalse(window.elapse(LONG_PRESS_MS))
    }

    @Test
    fun the_timeout_waits_only_for_what_is_left() {
        val window = HoldWindow(LONG_PRESS_MS, 0L)
        assertFalse(window.elapse(120L))

        assertEquals(380L, window.left)
        assertTrue(window.open)
    }

    @Test
    fun an_event_stamped_before_the_last_one_takes_no_time_back() {
        val window = HoldWindow(LONG_PRESS_MS, 100L)
        window.elapse(300L)
        window.elapse(250L)

        assertEquals(300L, window.left)
    }
}
