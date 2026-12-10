// The time grid: one canvas, one gesture handler, the days one continuous strip.
//
// What used to be a `HorizontalPager` of `CalendarGrid`s, each with its own vertical scroll, its own
// horizontal scroll, a pinch modifier, and one composable per event, is this: a single `Canvas` and
// a single `pointerInput`. The weeks the strip is showing, and the ones next to them, are painted
// *before* the swipe rather than inside it, so a fling never stops to build the week it is flinging
// towards.
//
// The grid is a PULL, not a pushed snapshot. `pageFor` is a direct, synchronous, argument-taking
// query over the core's in-memory cache, it never touches the store or the network, and the CLIENT
// owns the anchor. That is what makes several live weeks possible at all: one snapshot slot cannot
// hold them, and a fire-and-forget dispatch would let two quick swipes race and settle the grid on
// last week after the user had already swiped to next. A pull cannot arrive out of order.
package eu.allodia.mailcal

import androidx.compose.animation.rememberSplineBasedDecay
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.Alignment
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import java.time.LocalDate
import java.util.Locale
import uniffi.mailcal_bindings.CalendarPage
import uniffi.mailcal_bindings.Swatch

/** The day headings' row: a weekday label over a 28dp date circle, with a little air. */
private val HEADER_HEIGHT = 56.dp
private val DIVIDER = 1.dp

/**
 * How close to a block's top or bottom a press-and-hold has to land to mean "resize" rather than
 * "move".
 *
 * Generous, because the target is a *hidden* edge and a finger is about 9mm wide, and harmless,
 * because it only applies once the block is at least three of these tall (`resizeZoneApplies`).
 * Below that the two zones would meet and every hold on a short event would be a resize of
 * something whose middle you cannot reach.
 */
private val RESIZE_EDGE = 14.dp

/**
 * The zoomable time grid, its days one continuous strip.
 *
 * [anchorFor] maps a week offset to the date that week starts on, the core's `week_start_date`
 * applied at the origin, then whole weeks from there. The core never learns where the user is.
 *
 * [onShown] hears the days on screen as they change, which is what the title names. [onRest] hears
 * them when the strip has landed on a day, which is when the focus follows.
 */
@Composable
@Suppress("LongParameterList", "LongMethod")
internal fun CalendarSurface(
    state: CalendarSurfaceState,
    pageFor: (from: LocalDate, columns: Int) -> CalendarPage,
    anchorFor: (week: Int) -> LocalDate,
    /** The date the origin week starts on. The cache is keyed on it: move the origin, a view switch,
     *  a jump home, and every page held here is about a different week. */
    origin: LocalDate,
    calendarVersion: Int,
    today: LocalDate,
    /** The first day of the week holding [focus]. */
    weekStart: LocalDate,
    nowMinutes: Int,
    use24Hour: Boolean,
    locale: Locale,
    /** The settled shape, so a recentre frames the work week from its first day and everything else
     *  on the focus ([framingColumn]). Only read when the recentre effect fires, a zoom does not
     *  re-frame. */
    mode: CalendarMode,
    recentreToken: Int,
    nowRequest: Int = 0,
    onZoomSettled: (CalendarMode) -> Unit,
    /** A tap on an event block or all-day band opens that event's detail. */
    onOpenEvent: (EventOpen) -> Unit,
    /** Whether any calendar can take a new event, a press-and-hold on empty grid draws one out. */
    canCreateEvent: Boolean,
    /** The swatch of the calendar a new event would be filed on, which is what a drawn slot wears. */
    createSwatch: Swatch,
    /** A press-and-hold ended: move or resize the event it held, or create the slot it drew. */
    onDrop: (CalendarDragState) -> Unit,
    /** The day the grid frames on when it opens or comes home: today, unless the focus is elsewhere. */
    focus: LocalDate = today,
    /** The first day on screen and how many, whenever either changes. */
    onShown: (first: LocalDate, count: Int) -> Unit = { _, _ -> },
    /** The strip has landed on a day: the first day on screen and how many. */
    onRest: (first: LocalDate, count: Int) -> Unit = { _, _ -> },
    /** The grid has re-framed after the origin moved. */
    onRecentred: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val ctx = LocalContext.current
    val dark = LocalAppDark.current
    val theme = surfaceTheme(createSwatch)
    val strings = remember(ctx, use24Hour) { SurfaceStrings.of(ctx, use24Hour) }
    val measurer = rememberTextMeasurer(cacheSize = TEXT_CACHE)

    // The live weeks. Keyed on everything a page's *paint* depends on and nothing else, a zoom is
    // deliberately not in that list, which is the whole point: pinching cannot invalidate this.
    //
    // Held in a map across week changes rather than rebuilt from scratch, so crossing into a week
    // builds only the week that just came into reach; the others are already painted.
    val cache = remember(origin, calendarVersion, dark, use24Hour, locale, theme) {
        HashMap<Int, PagePaint>()
    }
    // The anchor week and the one after it are the only two ever on screen, because the strip is kept
    // inside its anchor week and a zoom shows fewer columns of a week, never more. A week is built in
    // composition when the anchor moves onto it, so the window keeps the weeks a coast is about to
    // reach already painted: one before the anchor and two after.
    val pages = remember(cache, state.week) {
        val live = (state.week - LIVE_PAGES_BEFORE)..(state.week + LIVE_PAGES_AFTER)
        cache.keys.retainAll { it in live }
        live.associateWith { week ->
            cache.getOrPut(week) {
                CalendarTrace.painted()
                pageFor(anchorFor(week), DAYS_IN_WEEK).toPaint(ctx, theme, dark, use24Hour, locale)
            }
        }
    }

    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val widthPx = with(density) { maxWidth.toPx() }
        val gutterPx = with(density) { GUTTER.toPx() }
        val dayViewport = (widthPx - gutterPx).coerceAtLeast(0f)
        // Both read the strip's offset, which moves every frame, and both change only now and then, so
        // composition runs when they do and not on every frame.
        val seam by remember(state, dayViewport) {
            derivedStateOf { state.secondWeekVisible(dayViewport) }
        }
        val shown by remember(state, dayViewport) {
            derivedStateOf { state.shownDays(dayViewport) }
        }
        // The banner is one height for the whole surface: the tallest of the weeks on screen.
        val lanes = maxOf(
            pages[state.week]?.lanes ?: 0,
            if (seam) pages[state.week + 1]?.lanes ?: 0 else 0,
        )
        val viewport = with(density) {
            SurfaceViewport(
                width = widthPx,
                height = maxHeight.toPx(),
                gutter = gutterPx,
                headerHeight = HEADER_HEIGHT.toPx(),
                laneHeight = LANE_HEIGHT.toPx(),
                dividerHeight = DIVIDER.toPx(),
                lanes = lanes,
            )
        }
        // Read fresh on every pointer event, and **never captured**. The gesture handler is launched
        // once and lives across every swipe and every zoom: anything it closed over at launch, the
        // pages, their lane count, the callbacks, would still be last week's by the time a finger
        // landed. The viewport carries the live lane count, so the handler needs nothing else.
        val live by rememberUpdatedState(viewport)
        val settle by rememberUpdatedState(onZoomSettled)
        val livePages by rememberUpdatedState(pages)
        val openEvent by rememberUpdatedState(onOpenEvent)
        val drop by rememberUpdatedState(onDrop)
        val canCreate by rememberUpdatedState(canCreateEvent)
        val shownTo by rememberUpdatedState(onShown)
        val restTo by rememberUpdatedState(onRest)
        val recentred by rememberUpdatedState(onRecentred)
        val liveAnchor by rememberUpdatedState(anchorFor)
        val metrics = state.metrics(viewport)
        val haptics = LocalHapticFeedback.current
        val resizeEdge = with(density) { RESIZE_EDGE.toPx() }

        // **Every bound the scroll clamps against is a function of the zoom and the banner, and both
        // move without a finger on the glass.** Pick a shape from the menu and the columns change
        // width with nothing having touched the strip; swipe to a week with fewer all-day lanes and
        // the grid grows taller, `maxScrollY` shrinks, and the day is left scrolled past its own
        // midnight. So the clamp belongs *here*, after every composition, against whatever the
        // metrics have just become, and not at the half-dozen call sites that can move them. It is a
        // no-op in the steady state, and during a pinch it re-does what the pinch already did.
        SideEffect { state.clampScroll(metrics) }

        val scope = rememberCoroutineScope()
        val decay = rememberSplineBasedDecay<Float>()
        val driver = remember(state, scope, decay) {
            CalendarSurfaceDriver(state, scope, decay) {
                val rested = state.shownDays(live.dayViewport)
                restTo(dateOfDay(shownFirst(rested), liveAnchor), shownCount(rested))
            }
        }

        // The days on screen, for the title and for the cards beside the grid.
        LaunchedEffect(shown, origin) {
            shownTo(dateOfDay(shownFirst(shown), liveAnchor), shownCount(shown))
        }

        // Open at roughly now, with a little context above it. Landing on the right week but the wrong
        // end of it is only half a jump home, so the day axis frames on the focus too, except the
        // wide shapes, which always open on the week's first day (see [framingColumn]).
        LaunchedEffect(Unit) {
            val m = state.metrics(live)
            state.scrollTo(m.hourHeight * ((nowMinutes - 90).coerceAtLeast(0) / 60f), m)
        }
        // A press of "Today" brings the current time into view, also when today was already shown.
        LaunchedEffect(nowRequest) {
            if (nowRequest == 0) return@LaunchedEffect
            val m = state.metrics(live)
            state.scrollTo(m.hourHeight * ((nowMinutes - 90).coerceAtLeast(0) / 60f), m)
        }
        // Keyed on the token ALONE. Keying it on the column width too would re-fire on every frame of
        // a pinch, that is what a pinch changes, and drag the grid home under the user's fingers.
        LaunchedEffect(recentreToken) {
            // A coast still running would go on adding to the reframed strip and land days away.
            driver.stop()
            state.cancelDrag()
            // The shape is seeded first: the columns' width is what a column index is multiplied by.
            if (mode.isGrid) state.resetDays(mode.columns)
            state.resetWeek()
            state.frameColumn(framingColumn(mode, focus, weekStart), state.metrics(live))
            recentred()
        }

        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(state, driver) {
                    calendarSurfaceGestures(
                        state = state,
                        driver = driver,
                        viewport = { live },
                        onZoomSettled = {
                            val settled = state.settleZoom(live)
                            CalendarTrace.settled(state.settledHours(), settled.columns)
                            settle(settled)
                        },
                        onTap = { at ->
                            // A tap on an event opens its detail. Hit-test with the renderer's own
                            // geometry (§7, the same rects SurfaceSemantics places nodes at), so a
                            // tap lands on exactly what is drawn.
                            val m = state.metrics(live)
                            val hit = livePages.eventAt(at, m, state)
                            if (hit != null) {
                                openEvent(hit)
                            } else {
                                // Otherwise the banner is the one thing you can tap, and only when it
                                // is actually hiding something. `live.lanes` is the tallest week on
                                // screen, not the count the grid had when this handler was launched.
                                val inBanner = at.y >= m.viewport.headerHeight && at.y < m.contentTop
                                if (inBanner && allDayOverflows(live.lanes)) state.toggleBanner()
                            }
                        },
                        dragAt = { at ->
                            // Same geometry as the tap and the semantics overlay, for the same
                            // reason: a finger, a screen reader and the pixels must agree.
                            livePages.dragAt(
                                at = at,
                                m = state.metrics(live),
                                state = state,
                                resizeEdge = resizeEdge,
                                canCreate = canCreate,
                            )?.also {
                                // The one thing that tells a user the grid has taken hold of the
                                // block, before a single pixel has moved.
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                            }
                        },
                        onDrop = { drop(it) },
                    )
                },
        ) {
            val scrollY = state.scrollY
            val stripX = state.stripX
            val anchor = state.week
            val drag = state.drag
            // The live width at rest; the width the pinch began at while it is in flight. Text is laid
            // out against this and clipped to the real rectangle, see CalendarSurfaceState.
            val shapeWidth =
                if (state.shapedDayWidth > 0f) state.shapedDayWidth else metrics.dayWidth
            for (relative in 0..1) {
                val page = pages[anchor + relative] ?: continue
                drawCalendarPage(
                    page = page,
                    m = metrics,
                    theme = theme,
                    strings = strings,
                    measurer = measurer,
                    scrollY = scrollY,
                    weekLeft = metrics.gutter + relative * metrics.weekWidth - stripX,
                    expanded = state.bannerExpanded,
                    // The now line only appears when one of THIS week's columns actually is today, so
                    // scrolling away from this week hides it rather than drawing it on some Wednesday.
                    todayIndex = page.todayIndex(today),
                    nowMinutes = nowMinutes,
                    shapeWidth = shapeWidth,
                    // Only the week the press landed in draws the drag. The other one is a different
                    // week, and painting the preview on it would show the event in two places at once.
                    drag = if (drag != null && drag.week == anchor + relative) drag else null,
                )
            }
            drawGridChrome(
                page = pages[anchor] ?: EMPTY_PAGE_PAINT,
                m = metrics,
                theme = theme,
                strings = strings,
                measurer = measurer,
                scrollY = scrollY,
            )
        }

        // **`isMaterialized == false` does not mean "no events".** It means the engine has not looked
        // this far yet, and a confidently empty week is a lie that looks exactly like a real answer.
        // So the grid stays, and the pill says the period is loading, pinned below the banner where
        // it is on screen at any hour (`docs/calendar.md`, "Showing a period that is loading").
        val loading = pages[state.week]?.isMaterialized == false ||
            (seam && pages[state.week + 1]?.isMaterialized == false)
        if (loading) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = GUTTER, top = with(density) { metrics.contentTop.toDp() } + 12.dp),
                contentAlignment = Alignment.TopCenter,
            ) {
                CalendarLoadingPill(strings.loading, spoken = false)
            }
        }

        // A canvas speaks to nobody. The blocks keep their full spoken labels, §4 is not negotiable:
        // but the nodes that carry them are materialized ONLY when a screen reader is actually
        // listening: they cost layout, and a pinch would pay it sixty times a second for a service
        // that is not running.
        if (rememberTouchExploration()) {
            SurfaceSemantics(pages, metrics, state, strings, today, nowMinutes, density)
        }
    }
}

/** How many laid-out lines the measurer holds. A busy week at a readable zoom is well under this. */
private const val TEXT_CACHE = 256

/**
 * Weeks held painted either side of the two the strip can show.
 *
 * The strip is kept inside its anchor week, so at most the anchor and the next are on screen. One
 * either side keeps the weeks a coast is about to cross already painted: only the week that newly comes
 * into reach is built, on the frame the anchor re-anchors onto it, in composition and not off-thread.
 */
private const val LIVE_PAGES_BEFORE = 1
private const val LIVE_PAGES_AFTER = 2

/** The theme's colours and type, read once, a `DrawScope` cannot see `MaterialTheme`. */
@Composable
private fun surfaceTheme(createSwatch: Swatch): SurfaceTheme {
    val colors = MaterialTheme.colorScheme
    val type = MaterialTheme.typography
    val camera = painterResource(R.drawable.ic_videocam)
    val repeat = painterResource(R.drawable.ic_repeat)
    return remember(colors, type, createSwatch, camera, repeat) {
        SurfaceTheme(
            primary = colors.primary,
            outlineVariant = colors.outlineVariant,
            error = colors.error,
            surface = colors.surface,
            blockBase = type.labelSmall,
            weekday = type.labelSmall.copy(color = colors.onSurfaceVariant),
            weekdayToday = type.labelSmall.copy(color = colors.primary),
            dayNumber = type.titleSmall.copy(color = colors.onSurface),
            dayNumberToday = type.titleSmall.copy(color = colors.onPrimary),
            hour = type.labelSmall.copy(color = colors.onSurfaceVariant),
            weekLabel = type.labelSmall.copy(color = colors.onSurfaceVariant),
            weekNumber = type.labelLarge.copy(color = colors.onSurfaceVariant),
            allDay = type.labelSmall.copy(color = colors.onSurfaceVariant),
            more = type.labelSmall.copy(color = colors.onSurfaceVariant),
            dragFill = parseHexColor(createSwatch.background),
            dragBorder = parseHexColor(createSwatch.border),
            pillFill = colors.inverseSurface,
            pillLabel = type.labelMedium.copy(color = colors.inverseOnSurface),
            camera = camera,
            repeat = repeat,
        )
    }
}
