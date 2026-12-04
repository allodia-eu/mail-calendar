// The spoken grid: an invisible, focusable node over every drawn thing that has something to say.
//
// A canvas has no accessibility tree, so the nodes are materialized only when a screen reader is
// actually listening: they cost layout, and a pinch would pay it sixty times a second for a service
// that is not running. The rectangles come from the renderer's own functions, never a second copy of
// them, so a node can never land somewhere its event is not drawn.
package eu.allodia.mailcal

import android.view.accessibility.AccessibilityManager
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import java.time.LocalDate

/** Whether a screen reader is actually exploring by touch right now. */
@Composable
internal fun rememberTouchExploration(): Boolean {
    val ctx = LocalContext.current
    val manager = remember(ctx) { ctx.getSystemService(AccessibilityManager::class.java) }
    var enabled by remember { mutableStateOf(manager?.isTouchExplorationEnabled == true) }
    DisposableEffect(manager) {
        val listener = AccessibilityManager.TouchExplorationStateChangeListener { enabled = it }
        manager?.addTouchExplorationStateChangeListener(listener)
        onDispose { manager?.removeTouchExplorationStateChangeListener(listener) }
    }
    return enabled
}

/**
 * The nodes for the weeks the strip is showing, the anchor week and, across a seam, the one after it.
 *
 * A node wholly beside the day viewport is one the reader cannot reach, so none is offered for it.
 */
@Composable
@Suppress("LongParameterList")
internal fun SurfaceSemantics(
    pages: Map<Int, PagePaint>,
    m: SurfaceMetrics,
    state: CalendarSurfaceState,
    strings: SurfaceStrings,
    today: LocalDate,
    nowMinutes: Int,
    density: Density,
) {
    Box(modifier = Modifier.fillMaxSize()) {
        pages[state.week]?.let { anchor ->
            Node(anchor.weekSpoken, Rect(0f, 0f, m.gutter, m.viewport.headerHeight), density)
        }
        val last = if (state.secondWeekVisible(m.dayViewport)) 1 else 0
        for (relative in 0..last) {
            val week = state.week + relative
            val page = pages[week] ?: continue
            WeekNodes(page, m, state, strings, today, nowMinutes, density, state.weekLeft(week, m))
        }
    }
}

@Composable
@Suppress("LongParameterList")
private fun WeekNodes(
    page: PagePaint,
    m: SurfaceMetrics,
    state: CalendarSurfaceState,
    strings: SurfaceStrings,
    today: LocalDate,
    nowMinutes: Int,
    density: Density,
    weekLeft: Float,
) {
    val lane = m.viewport.laneHeight
    val drawn = allDayDrawnLanes(page.lanes, state.bannerExpanded)
    // The banner sits under the headings and does not scroll with the hours; the grid does. Both are
    // offset sideways by where the week is.
    val banner = Offset(m.gutter + weekLeft, m.viewport.headerHeight)
    val grid = Offset(m.gutter + weekLeft, m.contentTop - state.scrollY)

    page.bands.forEach { band ->
        if (band.span.lane >= drawn) return@forEach
        Node(band.spoken, m.bandRect(band.span).translate(banner).reachable(m, m.viewport.headerHeight), density)
    }
    if (!state.bannerExpanded) {
        page.moreSpoken.forEachIndexed { day, spoken ->
            if (spoken.isEmpty()) return@forEachIndexed
            Node(spoken, m.moreRect(day, drawn).translate(banner).reachable(m, m.viewport.headerHeight), density)
        }
    }
    page.blocks.forEach { block ->
        Node(block.spoken, m.blockRect(block).translate(grid).reachable(m, m.contentTop), density)
    }
    // Only on a week that actually contains today: scrolling away hides the line, so it must hide what
    // the line says too.
    if (page.todayIndex(today) >= 0) {
        val y = m.contentTop + m.hourHeight * (nowMinutes / 60f) - state.scrollY
        Node(strings.now, Rect(m.gutter, y - 1f, m.width, y + 1f).reachable(m, m.contentTop), density)
    }
    if (!page.isMaterialized) {
        Node(
            strings.loading,
            Rect(m.gutter, m.contentTop, m.width, m.contentTop + lane).reachable(m, m.contentTop),
            density,
        )
    }
}

/**
 * This rectangle cut to the day viewport (beside the pinned ruler, inside the surface), or an empty
 * one when nothing of it is left. [top] is the viewport's top edge: the grid's below the banner, the
 * banner's below the headings.
 */
private fun Rect.reachable(m: SurfaceMetrics, top: Float = 0f): Rect {
    val cut = intersect(Rect(m.gutter, top, m.width, m.viewport.height))
    return if (cut.width <= 0f || cut.height <= 0f) Rect.Zero else cut
}

/** One invisible node: a rectangle that says what is drawn under it. */
@Composable
private fun Node(label: String, rect: Rect, density: Density) {
    if (label.isEmpty() || rect.width <= 0f || rect.height <= 0f) return
    with(density) {
        Box(
            modifier = Modifier
                .offset(x = rect.left.toDp(), y = rect.top.toDp())
                .size(width = rect.width.toDp(), height = rect.height.toDp())
                .semantics { contentDescription = label },
        )
    }
}
