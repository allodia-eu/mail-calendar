// The single gesture owner's state machine: the strip, the zoom, and what keeps them valid.
//
// The days are one continuous strip, an anchor week plus an offset into it. The tests below state the
// rules that make it one: a pan runs straight through a week boundary, the strip rests on a day, and
// a zoom keeps the content under the fingers still.
package eu.allodia.mailcal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

// A 700x600 grid with a 52px hour ruler: the day columns get 648px.
private fun viewport(lanes: Int = 0) = SurfaceViewport(
    width = 700f,
    height = 600f,
    gutter = 52f,
    headerHeight = 56f,
    laneHeight = 24f,
    dividerHeight = 1f,
    lanes = lanes,
)

private fun state(hours: Int = 12, days: Int = 7) = CalendarSurfaceState(hours, days)

class CalendarSurfaceStateTest {

    @Test
    fun a_pan_runs_straight_through_the_week_boundary_without_a_wall() {
        // THE reachability bug. From Monday to Wednesday in the three-day zoom, a sideways pan toward
        // the future must reach Thursday to Saturday, then Friday to Sunday, then the next week, one
        // finger and no hand-off. Day 0 is the origin Monday.
        val s = state(days = 3)
        val v = viewport()
        val m = s.metrics(v)
        assertEquals(216f, m.dayWidth, 0.01f) // 648px of day viewport over three columns

        fun first() = shownFirst(s.shownDays(v.dayViewport))
        assertEquals(0, first())

        val seen = mutableListOf<Int>()
        repeat(8) {
            s.panX(-m.dayWidth, m)
            seen += first()
        }
        assertEquals(
            "every day was reached, through Sunday and into the next week",
            listOf(1, 2, 3, 4, 5, 6, 7, 8),
            seen,
        )
        assertEquals("the anchor moved on once the left edge crossed the boundary", 1, s.week)
        assertEquals(1f * m.dayWidth, s.stripX, 0.01f)
    }

    @Test
    fun the_days_on_screen_after_reaching_thursday_and_then_friday_are_the_right_three() {
        val s = state(days = 3)
        val v = viewport()
        val m = s.metrics(v)
        s.panX(-3 * m.dayWidth, m) // Thursday
        assertEquals(3, shownFirst(s.shownDays(v.dayViewport)))
        assertEquals(3, shownCount(s.shownDays(v.dayViewport)))
        s.panX(-m.dayWidth, m) // Friday to Sunday
        assertEquals(4, shownFirst(s.shownDays(v.dayViewport)))
        assertEquals(
            "Friday to Sunday is the whole of what is on screen, not a week's seven",
            3,
            shownCount(s.shownDays(v.dayViewport)),
        )
    }

    @Test
    fun the_offset_stays_inside_its_anchor_week_whichever_way_it_is_pushed() {
        val s = state(days = 3)
        val m = s.metrics(viewport())
        s.panX(-5000f, m)
        assertTrue(s.stripX >= 0f && s.stripX < m.weekWidth)
        s.panX(12_000f, m)
        assertTrue(s.stripX >= 0f && s.stripX < m.weekWidth)
        assertTrue("it went back through the origin", s.week < 0)
    }

    @Test
    fun re_anchoring_moves_no_day_by_a_pixel() {
        // The two terms cancel: day n of week k is at (k - week) * weekWidth + n * dayWidth - stripX.
        val s = state(days = 3)
        val m = s.metrics(viewport())
        s.panX(-1400f, m) // still inside the week
        val before = s.weekLeft(1, m)
        s.panX(-300f, m) // crosses the boundary
        assertEquals(1, s.week)
        assertEquals(before - 300f, s.weekLeft(1, m), 0.01f)
    }

    @Test
    fun reversing_a_drag_needs_no_special_case() {
        val s = state(days = 3)
        val m = s.metrics(viewport())
        s.panX(-2000f, m)
        s.panX(2000f, m)
        assertEquals(0, s.week)
        assertEquals(0f, s.stripX, 0.01f)
    }

    @Test
    fun the_strip_comes_to_rest_on_the_nearest_day_at_every_zoom() {
        for (days in listOf(1, 3, 5, 7)) {
            val s = state(days = days)
            val m = s.metrics(viewport())
            s.panX(-(m.dayWidth * 2 + m.dayWidth * 0.4f), m)
            assertEquals("$days columns: 2.4 days is nearer 2", 2, s.nearestDay(m))
            s.panX(-m.dayWidth * 0.2f, m)
            assertEquals("$days columns: 2.6 days is nearer 3", 3, s.nearestDay(m))
        }
    }

    @Test
    fun the_nearest_day_can_be_in_the_next_week() {
        val s = state(days = 3)
        val m = s.metrics(viewport())
        // 6.9 days in: Sunday's column edge is 0.9 of a day behind, the next Monday is 0.1 ahead.
        s.panX(-m.dayWidth * 6.9f, m)
        assertEquals(7, s.nearestDay(m))
        s.landOnDay(7, m)
        assertEquals(1, s.week)
        assertEquals(0f, s.stripX, 0.001f)
        assertTrue(s.restsOnDay(m))
    }

    @Test
    fun landing_on_a_day_is_exact() {
        val s = state(days = 3)
        val m = s.metrics(viewport())
        s.panX(-1234f, m)
        assertFalse(s.restsOnDay(m))
        s.landOnDay(s.nearestDay(m), m)
        assertTrue(s.restsOnDay(m))
        assertEquals("a column edge, not a pixel near one", 0f, s.stripX % m.dayWidth, 0.001f)
    }

    @Test
    fun the_banner_is_one_height_for_every_week_on_screen() {
        // Two weeks across a seam share one content top: the viewport's lane count is the larger.
        val s = state(days = 3)
        val quiet = s.metrics(viewport(lanes = 0))
        val busy = s.metrics(viewport(lanes = 2))
        assertEquals(quiet.contentTop + 2 * 24f, busy.contentTop, 0.01f)
        assertFalse("at rest on a week boundary there is one week", s.secondWeekVisible(648f))
        s.panX(-216f * 5, busy)
        assertTrue("Saturday to Monday straddles a seam", s.secondWeekVisible(648f))
    }

    @Test
    fun a_point_is_placed_in_the_week_it_falls_in() {
        val s = state(days = 3)
        val m = s.metrics(viewport())
        s.panX(-216f * 5, m) // Saturday, Sunday, Monday
        assertEquals(0, s.weekAt(m.gutter + 10f, m))
        assertEquals(0, s.weekAt(m.gutter + 2 * 216f - 1f, m)) // Sunday
        assertEquals(1, s.weekAt(m.gutter + 2 * 216f + 1f, m)) // Monday
        assertEquals(2 * 216f, s.weekLeft(1, m), 0.01f)
    }

    @Test
    fun the_dates_of_the_days_on_screen_follow_the_strip_across_a_week_boundary() {
        val origin = java.time.LocalDate.of(2026, 11, 30)
        val s = state(days = 3)
        val v = viewport()
        val m = s.metrics(v)
        s.panX(-m.dayWidth * 4, m) // Friday 4 December
        val shown = s.shownDays(v.dayViewport)
        val first = dateOfDay(shownFirst(shown)) { week -> origin.plusWeeks(week.toLong()) }
        assertEquals(java.time.LocalDate.of(2026, 12, 4), first)
        s.panX(-m.dayWidth * 3, m) // Monday 7 December
        val next = dateOfDay(shownFirst(s.shownDays(v.dayViewport))) { week -> origin.plusWeeks(week.toLong()) }
        assertEquals(java.time.LocalDate.of(2026, 12, 7), next)
    }

    @Test
    fun a_pinch_keeps_the_day_under_the_fingers_under_them() {
        val s = state(days = 3)
        val v = viewport()
        val before = s.metrics(v)
        s.panX(-before.dayWidth * 4f, before) // Friday at the left edge
        val focus = 100f
        fun dayUnderFinger(m: SurfaceMetrics) =
            s.week * DAYS_IN_WEEK + (s.stripX + focus) / m.dayWidth
        val under = dayUnderFinger(before)

        s.pinch(xScale = 1.5f, yScale = 1f, focusX = focus, focusY = 0f, viewport = v)
        val after = s.metrics(v)
        assertTrue("the columns must have widened", after.dayWidth > before.dayWidth)
        assertEquals("the day under the fingers moved", under, dayUnderFinger(after), 0.001f)
    }

    @Test
    fun a_pinch_can_pull_the_focus_back_into_the_week_before() {
        // No bound of its own: the strip is not a week, so a zoom out that pulls the focus left of the
        // anchor week's first day re-anchors on the week before instead of creeping the days sideways.
        val s = state(days = 3)
        val v = viewport()
        s.panX(-10f, s.metrics(v))
        s.pinch(xScale = 0.5f, yScale = 1f, focusX = 400f, focusY = 0f, viewport = v)
        assertEquals(-1, s.week)
        assertTrue(s.stripX >= 0f && s.stripX < s.metrics(v).weekWidth)
    }

    @Test
    fun the_hours_scroll_and_stop_at_the_ends_of_the_day() {
        val s = state(hours = 12)
        val m = s.metrics(viewport())
        // A 12-hour horizon over a 600px surface: a 50px hour, so the day is 1200px tall. The grid
        // viewport is shorter than the surface by the chrome above it.
        assertEquals(50f, m.hourHeight, 0.01f)
        assertEquals(1200f, m.gridHeight, 0.01f)

        s.panY(-200f, m) // finger up: later in the day
        assertEquals(200f, s.scrollY, 0.01f)

        s.panY(5000f, m)
        assertEquals("the day has a top", 0f, s.scrollY, 0.01f)
        s.panY(-5000f, m)
        assertEquals("and a bottom", m.maxScrollY, s.scrollY, 0.01f)
        assertTrue("which is the day, less what is on screen", m.maxScrollY < m.gridHeight)
    }

    @Test
    fun a_pinch_keeps_the_time_under_your_fingers_under_your_fingers() {
        // The whole point of anchoring. Scrolled to 09:00 with the fingers halfway down the grid, a
        // pinch must leave whatever they are touching exactly where it is, otherwise the grid slides
        // out from under the hand and appears to zoom about the top of the day.
        val s = state(hours = 12, days = 7)
        val v = viewport()
        val before = s.metrics(v)

        s.scrollTo(9 * before.hourHeight, before) // 09:00 at the top of the grid
        val focus = 100f // 100px into the grid: two hours further down, so 11:00 is under the finger
        val timeUnderFinger = (s.scrollY + focus) / before.hourHeight
        assertEquals(11f, timeUnderFinger, 0.01f)

        // Spread vertically: fewer hours on screen, a taller hour.
        s.pinch(xScale = 1f, yScale = 1.5f, focusX = 0f, focusY = focus, viewport = v)
        val after = s.metrics(v)
        assertTrue("an hour must have got taller", after.hourHeight > before.hourHeight)
        assertEquals(
            "the grid slid out from under the fingers",
            11f,
            (s.scrollY + focus) / after.hourHeight,
            0.01f,
        )
    }

    @Test
    fun a_pinch_does_not_pan_the_grid() {
        // The gap this whole refactor closes. The old pinch consumed nothing, it had to, or it
        // cancelled the pager's drag, so the scrollers underneath went on reading the same two
        // fingers and dragged the week around while it zoomed. Nobody is reading them now.
        val s = state(hours = 12, days = 3)
        val v = viewport()
        s.panX(-300f, s.metrics(v))
        s.panY(-100f, s.metrics(v))
        val stripX = s.stripX
        val scrollY = s.scrollY

        // A pinch that scales neither axis (the fingers are too close together on both to mean
        // anything) must move nothing at all, however far their midpoint has travelled.
        s.pinch(xScale = 1f, yScale = 1f, focusX = 400f, focusY = 250f, viewport = v)
        assertEquals("a pinch panned the days", stripX, s.stripX, 0.001f)
        assertEquals("a pinch panned the hours", scrollY, s.scrollY, 0.001f)
    }

    @Test
    fun the_shaper_sleeps_while_the_fingers_are_down() {
        // Measured on a real diary: a pinch's draw cost 3.4x a swipe's (1709us against 496us) while
        // drawing HALF as many blocks. Backwards, and the culprit is the one thing a zoom genuinely
        // changes. A swipe holds the column width still, so every text measurement hits the shaper's
        // cache for free; a pinch moves it every frame, taking the cache key with it, and re-shapes
        // every visible label sixty times a second. So the width the text is LAID OUT against stops
        // moving for the length of the gesture, while the rectangle it is clipped to keeps tracking
        // the fingers exactly as before.
        val s = state(days = 7)
        val v = viewport()
        val before = s.metrics(v).dayWidth
        assertEquals("at rest, the text is shaped against the real width", 0f, s.shapedDayWidth, 0f)

        s.beginZoom(s.metrics(v))
        assertEquals(before, s.shapedDayWidth, 0.01f)

        // The columns get much wider under the fingers...
        repeat(6) { s.pinch(xScale = 1.2f, yScale = 1f, focusX = 300f, focusY = 200f, viewport = v) }
        assertTrue("the geometry must follow the fingers", s.metrics(v).dayWidth > before * 1.5f)
        assertEquals(
            "...but the shaping width must not have moved at all",
            before,
            s.shapedDayWidth,
            0.01f,
        )

        // Fingers up: the labels may re-shape against the width they actually have.
        s.settleZoom(v)
        assertEquals(0f, s.shapedDayWidth, 0f)
    }

    @Test
    fun a_settled_pinch_moves_no_day() {
        // Thursday at the left edge, three columns. Pinch in to about 2.2 columns, lift: the snap goes
        // back to three columns, and the day at the left edge must still be Thursday.
        val s = state(hours = 12, days = 3)
        val v = viewport()
        s.panX(-3 * s.metrics(v).dayWidth, s.metrics(v))
        assertEquals(3f, s.dayPosition(v.dayViewport), 0.001f)

        s.pinch(xScale = 3f / 2.2f, yScale = 1f, focusX = 0f, focusY = 0f, viewport = v)
        assertEquals(CalendarMode.THREE_DAY, s.settleZoom(v))
        assertEquals("the left-edge day moved", 3f, s.dayPosition(v.dayViewport), 0.001f)
        assertEquals(3, shownFirst(s.shownDays(v.dayViewport)))
    }

    @Test
    fun a_settled_pinch_to_the_week_keeps_the_left_edge_day_and_the_strip_in_its_week() {
        val s = state(hours = 12, days = 3)
        val v = viewport()
        s.panX(-864f, s.metrics(v)) // day 4 at the left edge
        s.pinch(xScale = 3f / 6.4f, yScale = 1f, focusX = 0f, focusY = 0f, viewport = v)
        assertEquals(CalendarMode.WEEK, s.settleZoom(v))
        assertEquals(4f, s.dayPosition(v.dayViewport), 0.001f)
        assertTrue(s.stripX >= 0f && s.stripX < s.metrics(v).weekWidth)
    }

    @Test
    fun a_shape_picked_from_the_menu_cannot_leave_the_strip_outside_its_week() {
        // A pinch re-anchors as it goes, so it looked as though this was covered. Pick "3 days" from
        // the menu, scroll deep into the week, then "Week": the columns widen and an offset nobody
        // re-anchored would draw the week a thousand pixels off to the left, a grid that is simply
        // blank, no columns, no headings.
        val s = state(days = 3)
        val v = viewport()
        s.panX(-700f, s.metrics(v))
        assertEquals(700f, s.stripX, 0.01f)

        // The menu re-seeds the day axis. It does NOT clamp, nothing in the zoom knows a pixel.
        s.resetDays(7)
        val week = s.metrics(v)
        assertEquals("the week now fills the viewport", 648f, week.weekWidth, 0.01f)

        // Whatever the grid does next, it must not be drawn off its own screen.
        s.clampScroll(week)
        assertTrue(s.stripX >= 0f && s.stripX < week.weekWidth)
        assertEquals(1, s.week)
    }

    @Test
    fun a_week_with_fewer_all_day_lanes_cannot_leave_the_day_scrolled_past_midnight() {
        // The same bug wearing a different hat. Scroll to the bottom of a week whose banner is three
        // lanes tall, then swipe to a week with none: the banner's rows go back to the grid, the grid
        // gets taller, `maxScrollY` shrinks, and a scroll offset nobody re-clamped is now past the
        // end of the day, showing a strip of nothing below midnight.
        val s = state(hours = 12)
        val busy = viewport(lanes = 3)
        s.panY(-99_999f, s.metrics(busy)) // hard against the bottom of the day
        val bottom = s.scrollY
        assertEquals(s.metrics(busy).maxScrollY, bottom, 0.01f)

        val quiet = viewport(lanes = 0)
        assertTrue(
            "a week with no banner has more grid, so less to scroll",
            s.metrics(quiet).maxScrollY < bottom,
        )
        s.clampScroll(s.metrics(quiet))
        assertEquals(s.metrics(quiet).maxScrollY, s.scrollY, 0.01f)
    }

    @Test
    fun expanding_the_all_day_banner_costs_the_grid_its_room() {
        // The banner grows downwards into the grid, so the hours on screen shrink and the scroll has
        // further to go. An hour does NOT change height, the horizon is measured against the whole
        // surface, so a busier week cannot silently rescale the grid.
        val s = state(hours = 12)
        val lanes = 5
        val collapsed = s.metrics(viewport(lanes))
        s.toggleBanner()
        val expanded = s.metrics(viewport(lanes))

        assertEquals("an hour must not change height", collapsed.hourHeight, expanded.hourHeight, 0.01f)
        assertTrue("the banner must grow", expanded.bannerHeight > collapsed.bannerHeight)
        assertTrue("and the grid must give up the room", expanded.contentHeight < collapsed.contentHeight)
        assertTrue("so there is more day to scroll through", expanded.maxScrollY > collapsed.maxScrollY)
    }

    @Test
    fun the_collapsed_banner_never_grows_past_its_cap_however_busy_the_week() {
        val s = state()
        // Three lanes fit with no overflow row; twenty do not, and the banner still stops at three.
        assertEquals(3, s.metrics(viewport(lanes = 3)).bannerLanes)
        assertEquals(ALL_DAY_COLLAPSED_LANES, s.metrics(viewport(lanes = 20)).bannerLanes)
        s.toggleBanner()
        assertEquals("expanded, it shows every lane", 20, s.metrics(viewport(lanes = 20)).bannerLanes)
    }
}
