// The grid, drawn.
//
// The chrome, the hour ruler and the week number, is drawn once and pinned to the left edge. Each week
// the strip is showing, headings, all-day banner, gridlines, event blocks and the now line, is a
// sequence of draw calls into a single canvas, laid end to end behind that chrome with no gutter
// between them. Nothing here allocates: every colour, string and text style arrived precomputed in
// [PagePaint], and all a frame does is multiply the core's unit-free geometry, a day index, a
// wall-clock minute, a column fraction, by an hour height and a column width, and cull whatever falls
// outside the viewport.
package eu.allodia.mailcal

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.floor

/** The circle behind today's date, and the dot on the now line. */
private val TODAY_DIAMETER = 28.dp
private val NOW_DOT = 8.dp

/**
 * Draws the chrome that belongs to no week: the week number in the hour ruler's corner, the "all day"
 * label, the seam between the banner and the grid, and the hour ruler itself.
 *
 * [weekNumber] is the anchor week's, the one the strip's left edge is in. An empty [page] has none yet.
 */
@Suppress("LongParameterList")
internal fun DrawScope.drawGridChrome(
    page: PagePaint,
    m: SurfaceMetrics,
    theme: SurfaceTheme,
    strings: SurfaceStrings,
    measurer: TextMeasurer,
    scrollY: Float,
) {
    if (page.headings.isNotEmpty()) {
        val header = m.viewport.headerHeight
        val wk = measurer.line(strings.weekShort, theme.weekLabel, m.gutter)
        val number = measurer.line("${page.weekNumber}", theme.weekNumber, m.gutter)
        val stack = wk.size.height + number.size.height
        var y = (header - stack) / 2f
        drawText(wk, topLeft = Offset((m.gutter - wk.size.width) / 2f, y))
        y += wk.size.height
        drawText(number, topLeft = Offset((m.gutter - number.size.width) / 2f, y))
    }
    if (m.bannerLanes > 0) {
        val label = measurer.line(strings.allDay, theme.allDay, m.gutter - 6.dp.toPx())
        drawText(
            label,
            topLeft = Offset(
                m.gutter - label.size.width - 6.dp.toPx(),
                m.viewport.headerHeight + (m.bannerHeight - label.size.height) / 2f,
            ),
        )
    }
    // The seam between the chrome and the grid.
    drawLine(
        color = theme.outlineVariant,
        start = Offset(0f, m.contentTop),
        end = Offset(m.width, m.contentTop),
        strokeWidth = 1f,
    )
    drawHourRuler(m, theme, strings, measurer, scrollY, m.contentTop)
}

/**
 * Draws one week with its first day at [weekLeft], in surface coordinates: negative once it has
 * scrolled partly off to the left, and the next week's is where this one ends.
 *
 * [todayIndex] is `-1` unless one of *this week's* columns actually is today: the now line belongs to
 * today's column and nowhere else. Everything is clipped to the day viewport, so a week sliding under
 * the pinned ruler is cut by it.
 */
@Suppress("LongParameterList")
internal fun DrawScope.drawCalendarPage(
    page: PagePaint,
    m: SurfaceMetrics,
    theme: SurfaceTheme,
    strings: SurfaceStrings,
    measurer: TextMeasurer,
    scrollY: Float,
    weekLeft: Float,
    expanded: Boolean,
    todayIndex: Int,
    nowMinutes: Int,
    /**
     * The column width the **text** is laid out against, the live one at rest, and a frozen one for
     * the length of a pinch. Never the geometry: every rectangle below still scales every frame.
     */
    shapeWidth: Float,
    /** The drag in flight on **this** week, or `null`. */
    drag: CalendarDragState? = null,
) {
    if (page.headings.isEmpty()) return
    // Entirely off the side: only the weeks the strip is showing are ever asked for.
    if (weekLeft >= m.width || weekLeft + m.weekWidth <= m.gutter) return

    // Where the day viewport's left edge is, in this week's own coordinates.
    val viewLeft = m.gutter - weekLeft
    val contentTop = m.contentTop
    val bannerTop = m.viewport.headerHeight

    clipRect(left = m.gutter, top = 0f, right = m.width, bottom = bannerTop) {
        translate(left = weekLeft, top = 0f) {
            drawHeader(page, m, theme, measurer, viewLeft, todayIndex, shapeWidth)
        }
    }
    if (m.bannerLanes > 0) {
        clipRect(left = m.gutter, top = bannerTop, right = m.width, bottom = contentTop) {
            translate(left = weekLeft, top = bannerTop) {
                drawBanner(page, m, theme, measurer, viewLeft, expanded, shapeWidth)
            }
        }
    }
    clipRect(left = m.gutter, top = contentTop, right = m.width, bottom = m.height) {
        translate(left = weekLeft, top = contentTop - scrollY) {
            drawGridLines(page.headings.size, m, theme)
            drawBlocks(page, m, theme, measurer, scrollY, viewLeft, contentTop, shapeWidth, drag)
            if (todayIndex >= 0) drawNowLine(m, theme, todayIndex, nowMinutes)
            if (drag != null) {
                drawDrag(drag, page, m, theme, strings, measurer, shapeWidth, scrollY, viewLeft, contentTop)
            }
        }
    }
    // A week that is not materialized is drawn as any other: the pill over the canvas says it is
    // loading (`CalendarLoadingPill`).
}

// The column headings: each day's weekday and date, with today's number circled.
@Suppress("LongParameterList")
private fun DrawScope.drawHeader(
    page: PagePaint,
    m: SurfaceMetrics,
    theme: SurfaceTheme,
    measurer: TextMeasurer,
    viewLeft: Float,
    todayIndex: Int,
    shapeWidth: Float,
) {
    page.headings.forEachIndexed { index, heading ->
        if (!columnVisible(index, m, viewLeft)) return@forEachIndexed
        val today = index == todayIndex
        val centre = m.dayWidth * index + m.dayWidth / 2f
        val weekday = measurer.line(
            heading.weekday,
            if (today) theme.weekdayToday else theme.weekday,
            shapeWidth,
        )
        val date = measurer.line(
            heading.dayOfMonth,
            if (today) theme.dayNumberToday else theme.dayNumber,
            shapeWidth,
        )
        val diameter = TODAY_DIAMETER.toPx()
        val block = weekday.size.height + diameter
        val top = (m.viewport.headerHeight - block) / 2f
        drawText(weekday, topLeft = Offset(centre - weekday.size.width / 2f, top))
        val circle = top + weekday.size.height + diameter / 2f
        if (today) {
            drawCircle(theme.primary, radius = diameter / 2f, center = Offset(centre, circle))
        }
        drawText(
            date,
            topLeft = Offset(centre - date.size.width / 2f, circle - date.size.height / 2f),
        )
    }
}

// The band above the grid: all-day and multi-day events, each spanning whole day columns. Past the
// cap the last row is given over to a per-day "+N" chip, so a busy week never grows a banner that
// swallows the grid, and nothing is hidden without saying so.
@Suppress("LongParameterList")
private fun DrawScope.drawBanner(
    page: PagePaint,
    m: SurfaceMetrics,
    theme: SurfaceTheme,
    measurer: TextMeasurer,
    viewLeft: Float,
    expanded: Boolean,
    shapeWidth: Float,
) {
    val drawn = allDayDrawnLanes(page.lanes, expanded)
    page.bands.forEach { band ->
        if (band.span.lane >= drawn) return@forEach
        val rect = m.bandRect(band.span)
        if (rect.right <= viewLeft || rect.left >= viewLeft + m.dayViewport) return@forEach
        drawChip(
            rect, shapeWidth * band.span.days, band.fill, band.title,
            band.titleStyle, measurer, band.awaitingResponse, band.accent,
            camera = theme.camera.takeIf { band.hasConference },
            titleInset = allDayTitleInset(rect.left, band.span.days, m.dayWidth, viewLeft),
        )
    }
    if (!expanded) {
        page.moreLabels.forEachIndexed { day, text ->
            if (text.isEmpty()) return@forEachIndexed
            val rect = m.moreRect(day, drawn)
            if (rect.right <= viewLeft || rect.left >= viewLeft + m.dayViewport) return@forEachIndexed
            drawChip(rect, shapeWidth, Color.Transparent, text, theme.more, measurer)
        }
    }
}

// One all-day bar (or "+N" chip): a rounded fill with a single line of text inside it. A bar wears its
// calendar's colour as a block does (CalendarEventDraw.kt); a "+N" chip has no fill and no bar.
@Suppress("LongParameterList")
private fun DrawScope.drawChip(
    rect: Rect,
    shapeWidth: Float,
    fill: Color,
    text: String,
    style: TextStyle,
    measurer: TextMeasurer,
    awaiting: Boolean = false,
    accent: Color = Color.Transparent,
    /** The camera after the text, for a bar whose event has a video meeting. */
    camera: Painter? = null,
    /** How far in from the bar's start the title sits, to stay on screen ([allDayTitleInset]). */
    titleInset: Float = 0f,
) {
    val pad = 1.dp.toPx()
    val event = fill != Color.Transparent
    val start = if (event) EVENT_LABEL_START.toPx() else 5.dp.toPx()
    val end = if (event) EVENT_LABEL_PAD.toPx() else 5.dp.toPx()
    val body = Rect(rect.left + pad, rect.top + pad, rect.right - pad, rect.bottom - pad)
    if (event) drawEventShape(body, fill, accent, awaiting, CORNER_RADIUS.toPx())
    // The text is laid out against the shape width, so the inset is too.
    val shapeInset = if (rect.width > 0f) titleInset * shapeWidth / rect.width else 0f
    val room = shapeWidth - pad * 2 - start - end - shapeInset
    if (room <= 0f) return
    val line = titleLine(measurer, text, style, room, camera = camera)
    clipRect(body.left, body.top, body.right, body.bottom) {
        drawTitleLine(
            line,
            topLeft = Offset(
                body.left + titleInset + start,
                rect.top + (rect.height - line.layout.size.height) / 2f,
            ),
        )
    }
}

// The hour ruler. Each label straddles its gridline (lifted half a line box) so "09" reads as the
// 09:00 boundary rather than as a name for the band beneath it. Midnight is left blank, its label
// would collide with the day headings directly above.
private fun DrawScope.drawHourRuler(
    m: SurfaceMetrics,
    theme: SurfaceTheme,
    strings: SurfaceStrings,
    measurer: TextMeasurer,
    scrollY: Float,
    contentTop: Float,
) {
    clipRect(left = 0f, top = contentTop, right = m.gutter, bottom = m.height) {
        translate(left = 0f, top = contentTop - scrollY) {
            val first = floor(scrollY / m.hourHeight).toInt().coerceAtLeast(1)
            val last = ceil((scrollY + m.contentHeight) / m.hourHeight).toInt()
                .coerceAtMost(HOURS_IN_DAY - 1)
            for (hour in first..last) {
                val text = strings.hours[hour]
                if (text.isEmpty()) continue
                val line = measurer.line(text, theme.hour, m.gutter - 6.dp.toPx())
                drawText(
                    line,
                    topLeft = Offset(
                        m.gutter - line.size.width - 6.dp.toPx(),
                        m.hourHeight * hour - line.size.height / 2f,
                    ),
                )
            }
        }
    }
}

// The hour lines and the day dividers, 23 and 6 of them, drawn unconditionally and left to the clip.
// Culling them would cost more arithmetic than the lines themselves; the blocks are where culling
// earns its keep, because a block carries text.
private fun DrawScope.drawGridLines(days: Int, m: SurfaceMetrics, theme: SurfaceTheme) {
    for (hour in 1 until HOURS_IN_DAY) {
        val y = m.hourHeight * hour
        drawLine(theme.outlineVariant, Offset(0f, y), Offset(m.weekWidth, y), strokeWidth = 1f)
    }
    // Through `days` inclusive: the last divider is the week's right edge, which is the seam with the
    // next week, so the strip draws one at every day boundary.
    for (day in 1..days) {
        val x = m.dayWidth * day
        drawLine(theme.outlineVariant, Offset(x, 0f), Offset(x, m.gridHeight), strokeWidth = 1f)
    }
}

// The red now line, across the whole week with a dot on today's column, the standard affordance, and
// the reason the grid always opens scrolled to roughly now.
private fun DrawScope.drawNowLine(
    m: SurfaceMetrics,
    theme: SurfaceTheme,
    todayIndex: Int,
    nowMinutes: Int,
) {
    val y = m.hourHeight * (nowMinutes / 60f)
    drawLine(theme.error, Offset(0f, y), Offset(m.weekWidth, y), strokeWidth = 2.dp.toPx())
    drawCircle(
        color = theme.error,
        radius = NOW_DOT.toPx() / 2f,
        center = Offset(m.dayWidth * todayIndex, y),
    )
}

/** Whether day column [index] has any part of it on screen. */
private fun columnVisible(index: Int, m: SurfaceMetrics, viewLeft: Float): Boolean {
    val x = m.dayWidth * index
    return x + m.dayWidth > viewLeft && x < viewLeft + m.dayViewport
}

/**
 * One line of text, measured.
 *
 * The width is floored to a multiple of [MEASURE_BUCKET] before it reaches the measurer's cache.
 * A pinch changes a column's width by a fraction of a pixel per frame, and an exact width would miss
 * the cache on **every** frame, re-shaping every visible label sixty times a second, which is the
 * cost this whole file exists to remove. Flooring (never rounding up) keeps the measured line no
 * wider than the room it has, so a title still ellipsises inside its block rather than spilling out
 * of it.
 */
internal fun TextMeasurer.line(
    text: String,
    style: TextStyle,
    maxWidth: Float,
    maxLines: Int = 1,
): TextLayoutResult {
    CalendarTrace.measured()
    return measure(
        text = text,
        style = style,
        overflow = TextOverflow.Ellipsis,
        softWrap = maxLines > 1,
        maxLines = maxLines,
        constraints = Constraints(
            maxWidth = (floor(maxWidth / MEASURE_BUCKET) * MEASURE_BUCKET).toInt().coerceAtLeast(0),
        ),
    )
}

private const val MEASURE_BUCKET = LABEL_STEP
