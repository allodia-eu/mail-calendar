// What a touch on the grid lands on: an event, a banner, a press-and-hold.
//
// Every test here is made against the renderer's own geometry (`blockRect`, `bandRect`), the same
// rectangles the spoken overlay places its nodes at, so a finger, a screen reader and the pixels
// agree. A grid resting across a seam holds two weeks, so a point is first placed in the week it falls
// in ([CalendarSurfaceState.weekAt]) and then tested against that week's page.
package eu.allodia.mailcal

import androidx.compose.ui.geometry.Offset

/**
 * The event a tap at [at] falls on, an all-day band in the banner, or a timed block in the grid:
 * with the occurrence it drew, or `null` for empty space.
 *
 * The band and grid regions are checked separately by the tap's `y`, so a block scrolled up under the
 * banner can't steal a banner tap.
 */
internal fun PagePaint.eventAt(
    at: Offset,
    m: SurfaceMetrics,
    weekLeft: Float,
    scrollY: Float,
    expanded: Boolean,
): EventOpen? {
    val header = m.viewport.headerHeight
    if (at.y >= header && at.y < m.contentTop) {
        val drawn = allDayDrawnLanes(lanes, expanded)
        val banner = Offset(m.gutter + weekLeft, header)
        bands.forEach { band ->
            if (band.span.lane < drawn && m.bandRect(band.span).translate(banner).contains(at)) {
                return EventOpen(band.account, band.event, band.occurrenceStart)
            }
        }
    } else if (at.y >= m.contentTop) {
        val grid = Offset(m.gutter + weekLeft, m.contentTop - scrollY)
        blocks.forEach { block ->
            if (m.blockRect(block).translate(grid).contains(at)) {
                return EventOpen(block.account, block.event, block.occurrenceStart)
            }
        }
    }
    return null
}

/** The event under [at], on whichever of the weeks in [pages] the point falls in. */
internal fun Map<Int, PagePaint>.eventAt(
    at: Offset,
    m: SurfaceMetrics,
    state: CalendarSurfaceState,
): EventOpen? {
    if (at.x < m.gutter) return null
    val week = state.weekAt(at.x, m)
    val page = this[week] ?: return null
    return page.eventAt(at, m, state.weekLeft(week, m), state.scrollY, state.bannerExpanded)
}

/**
 * What a press-and-hold at [at] means, on whichever week it falls in. The drag it returns carries
 * that week's index, counted from the origin ([CalendarDragState.week]).
 */
internal fun Map<Int, PagePaint>.dragAt(
    at: Offset,
    m: SurfaceMetrics,
    state: CalendarSurfaceState,
    resizeEdge: Float,
    canCreate: Boolean,
): CalendarDragState? {
    if (at.x < m.gutter) return null
    val week = state.weekAt(at.x, m)
    val page = this[week] ?: return null
    return page.dragAt(at, m, state.weekLeft(week, m), state.scrollY, resizeEdge, canCreate)
        ?.copy(week = week)
}
