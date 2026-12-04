// What the calendar is showing and where, the state a swipe, a view switch, and "back to today"
// all move.
//
// The Rust core never tracks where the user is: `calendarPage(view, anchor, weekStartsMonday)` is a
// pull with an argument, so the *client* owns the anchor. That makes this class the whole of the
// navigation model, and it is a plain class rather than a knot of `remember`s in the screen so the
// page<->date mapping is unit-testable without composing anything (cf. SwipeUndoController).
package eu.allodia.mailcal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.mailcal_bindings.CalendarLayout
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.temporal.ChronoUnit
import kotlin.math.abs
import java.util.Locale
import java.time.temporal.WeekFields

// The month's HorizontalPager needs a finite page count, so the calendar is a very long strip of pages
// with "now" in the middle. 5,000 strides either way is ~95 years of week-pages, far past the core's
// rolling horizon, which reports `isMaterialized = false` long before this runs out. Paging can't
// dead-end; it just stops having data, honestly. The time grid has no pager, and counts its weeks from
// the same origin.
internal const val CALENDAR_PAGE_COUNT = 10_001
internal const val CALENDAR_PAGE_ORIGIN = 5_000

/**
 * The shape the calendar is drawn in.
 *
 * The four grid shapes are **not four views**. They are four zoom levels of one grid: the core is
 * queried a whole week at a time, and the "view" is just how many columns are on screen. That is what
 * makes zooming smooth, the days never move, only their width changes.
 *
 * Snapping a zoom to a differently-anchored view is what made the old design jump: a Monday-aligned
 * week cannot contain an arbitrary three-day window, so a user reading Sunday-to-Tuesday who pinched
 * outwards was shown the *previous* Monday-to-Sunday, and two of their three days vanished.
 */
internal enum class CalendarMode {
    DAY,
    THREE_DAY,
    WORK_WEEK,
    WEEK,
    MONTH,
    AGENDA,
    ;

    /** Whether this is the month grid, a different layout, with no hour axis and no zoom. */
    val isMonth: Boolean get() = this == MONTH

    /** Whether this is the time grid, at any zoom. */
    val isGrid: Boolean get() = this in GRID_MODES

    /** How many of the week's seven columns this zoom level shows. */
    val columns: Int
        get() = when (this) {
            DAY -> 1
            THREE_DAY -> 3
            WORK_WEEK -> 5
            WEEK -> 7
            MONTH, AGENDA -> 0
        }

    /**
     * The columns to seed the day-axis zoom with.
     *
     * The month and the agenda have no columns of their own ([columns] is 0, and dividing the
     * viewport by it would be a crash or an infinity). But the grid is still *there*, one menu tap
     * away, so it is seeded with the whole week, which is what it should show when the user comes
     * back to it.
     */
    val gridColumns: Int get() = if (isGrid) columns else DAYS_IN_WEEK
}

private val GRID_MODES = setOf(
    CalendarMode.DAY,
    CalendarMode.THREE_DAY,
    CalendarMode.WORK_WEEK,
    CalendarMode.WEEK,
)

/**
 * The zoom level showing `columns` of the week's days, the inverse of [CalendarMode.columns].
 *
 * A settled pinch often lands exactly between two rungs (two columns is as close to one as to
 * three). The tie is broken **towards more days**, deliberately, rather than by whatever order a
 * set happens to iterate in: showing a day the user didn't ask for is a smaller sin than hiding one
 * they did.
 */
internal fun modeForColumns(columns: Int): CalendarMode =
    GRID_MODES.minWithOrNull(
        compareBy({ abs(it.columns - columns) }, { -it.columns }),
    ) ?: CalendarMode.THREE_DAY

/** The shape the grid opens in, before the core has said which one the user keeps. */
internal val DEFAULT_CALENDAR_MODE = CalendarMode.WEEK

/** The persisted core setting this mode is stored as, so the calendar reopens the way it was left. */
internal fun CalendarMode.toLayout(): CalendarLayout = when (this) {
    CalendarMode.DAY -> CalendarLayout.DAY
    CalendarMode.THREE_DAY -> CalendarLayout.THREE_DAY
    CalendarMode.WORK_WEEK -> CalendarLayout.WORK_WEEK
    CalendarMode.WEEK -> CalendarLayout.WEEK
    CalendarMode.MONTH -> CalendarLayout.MONTH
    CalendarMode.AGENDA -> CalendarLayout.AGENDA
}

/** The mode a persisted [CalendarLayout] restores to. */
internal fun CalendarLayout.toMode(): CalendarMode = when (this) {
    CalendarLayout.DAY -> CalendarMode.DAY
    CalendarLayout.THREE_DAY -> CalendarMode.THREE_DAY
    CalendarLayout.WORK_WEEK -> CalendarMode.WORK_WEEK
    CalendarLayout.WEEK -> CalendarMode.WEEK
    CalendarLayout.MONTH -> CalendarMode.MONTH
    CalendarLayout.AGENDA -> CalendarMode.AGENDA
}

/**
 * Maps week and month pages to anchor dates, keeps the focus date, and moves the origin when the user
 * switches view or jumps home.
 *
 * [origin] is the date page [CALENDAR_PAGE_ORIGIN] shows. It only moves on a deliberate jump, a
 * view switch or "back to today", never on a swipe, because a swipe is just a different page over
 * the same origin. [resetToken] changes whenever the origin moves, telling the screen to put the grid
 * and the month's pager back on the new origin.
 *
 * [weekStartFor] is the **core's** `week_start_date`. Every grid origin is seated through it, so a
 * week never begins on whatever day the shape before it was anchored on (docs/calendar.md section 3:
 * a Wednesday under the first heading is the misalignment that section forbids). The week start is
 * never derived here.
 */
internal class CalendarPager(
    today: LocalDate,
    mode: CalendarMode,
    private val weekStartFor: (LocalDate) -> LocalDate,
    private val core: CalendarFocus = LocalCalendarFocus(today),
) {
    /**
     * The calendar's **focus date**, which every view is drawn around (`docs/calendar.md`, "The focus
     * date"). The core holds it; this is its copy, moved only through [core] so the two agree.
     */
    var focus by mutableStateOf(today)
        private set

    /** The month page [focus] was last brought up to date on. */
    private var focusPage = CALENDAR_PAGE_ORIGIN

    /** A re-centre is on its way: the page the screen reports is the old origin's until it lands. */
    private var recentring = false

    /** The shape being drawn. */
    var mode by mutableStateOf(mode)
        private set

    /**
     * The date page [CALENDAR_PAGE_ORIGIN] shows: a week's first day, or for the month, a day in it.
     *
     * The month is seeded with today itself. Seeded with today's week start, a month opened in the
     * first days of a month whose first week began in the one before would show that earlier month.
     */
    var origin by mutableStateOf(if (mode.isMonth) today else weekStartFor(today))
        private set

    /** Bumped whenever [origin] moves, so the screen re-centres the pager on it. */
    var resetToken by mutableStateOf(0)
        private set

    /**
     * The anchor date `page` shows, the first day the core's query is asked for.
     *
     * A grid page is a **whole week**, whatever the zoom: it is the unit the core is queried in. So
     * the zoom never changes what this returns, only how many of that week's columns fit on screen.
     *
     * The month is the one shape a day-stride cannot express: months are 28–31 days long, so striding
     * by a constant would drift off the month within a year. It pages by calendar month instead.
     */
    fun anchorFor(page: Int): LocalDate {
        val step = (page - CALENDAR_PAGE_ORIGIN).toLong()
        return if (mode.isMonth) {
            // Anchor on the 1st, so adding months from (say) the 31st cannot silently clamp to the
            // 28th and lose a day each time.
            origin.withDayOfMonth(1).plusMonths(step)
        } else {
            origin.plusWeeks(step)
        }
    }

    /**
     * Brings [focus] up to the month page the pager settled on, through the core, which lands a step
     * into today's month on today.
     */
    fun settle(page: Int, today: LocalDate) {
        if (recentring || page == focusPage || !mode.isMonth) return
        focus = core.step(CalendarLayout.MONTH, page - focusPage, today)
        focusPage = page
    }

    /**
     * The time grid came to rest with [count] days from [first] on screen, wherever a swipe took it.
     *
     * The focus follows the days on screen. In a week or a work week it moves by whole weeks to the
     * week in the middle of the screen, through the core, so it keeps its weekday and a landing in
     * today's week lands on today; a weekend day the work week does not draw is still in that week, so
     * a switch to the work week cannot move it. A day and three days are anchored on the focus itself,
     * so it moves to the first day shown.
     */
    fun rest(first: LocalDate, count: Int, today: LocalDate) {
        if (recentring || count <= 0 || !mode.isGrid) return
        val last = first.plusDays(count - 1L)
        if (mode == CalendarMode.WEEK || mode == CalendarMode.WORK_WEEK) {
            val week = weekStartFor(focus)
            if (week >= weekStartFor(first) && week <= weekStartFor(last)) return
            val middle = weekStartFor(first.plusDays(count / 2L))
            val steps = (ChronoUnit.DAYS.between(week, middle) / DAYS_IN_WEEK).toInt()
            focus = core.step(CalendarLayout.WEEK, steps, today)
            return
        }
        if (focus < first || focus > last) {
            core.set(first)
            focus = first
        }
    }

    /** The screen has re-centred on [origin]: the month's page is the origin's again. */
    fun recentred() {
        recentring = false
        focusPage = CALENDAR_PAGE_ORIGIN
    }

    /**
     * Switches shape around the focus, which does not move: the week, then the month, then the week
     * again comes back to the same week. A grid is seated on the first day of the week holding it.
     */
    fun setMode(next: CalendarMode, currentPage: Int, today: LocalDate) {
        if (next == mode) return
        settle(currentPage, today)
        origin = if (next.isGrid) weekStartFor(focus) else focus
        mode = next
        recentre()
    }

    /** Puts the focus on `date` and the view around it (back to today). */
    fun focusOn(date: LocalDate) {
        core.set(date)
        focus = date
        origin = if (mode.isMonth) date else weekStartFor(date)
        recentre()
    }

    /** Puts the focus on `date`, a day pressed on `page`, without moving the view. */
    fun pick(date: LocalDate, page: Int) {
        core.set(date)
        focus = date
        focusPage = page
    }

    private fun recentre() {
        recentring = true
        resetToken += 1
    }

    /**
     * Changes the **zoom level** without touching the origin.
     *
     * The difference from [setMode] matters: that one re-origins on the page you are on, which is
     * right for a menu choice and wrong for a pinch. A zoom must leave the week exactly where it is:
     * the columns only get wider.
     */
    fun setZoom(next: CalendarMode) {
        if (next == mode || !next.isGrid) return
        mode = next
    }

}

/** The core's focus date (`MailcalApp.calendarFocus` and its kin), behind a seam a test can fake. */
internal interface CalendarFocus {
    fun set(date: LocalDate)

    /** Moves the focus `steps` periods of `layout` and returns where it landed. */
    fun step(layout: CalendarLayout, steps: Int, today: LocalDate): LocalDate
}

/**
 * A stand-in for a pager with no core behind it, the previews and the unit tests: it only shifts the
 * date. The rules (a step into today's week or month lands on today, a short month's last day) are
 * the core's alone, and the app always passes the core's.
 */
internal class LocalCalendarFocus(today: LocalDate) : CalendarFocus {
    private var focus = today

    override fun set(date: LocalDate) {
        focus = date
    }

    override fun step(layout: CalendarLayout, steps: Int, today: LocalDate): LocalDate {
        focus = if (layout == CalendarLayout.MONTH) {
            focus.plusMonths(steps.toLong())
        } else {
            focus.plusWeeks(steps.toLong())
        }
        return focus
    }
}

/** The app's [CalendarFocus]: the core's own. */
internal class CoreCalendarFocus(private val app: uniffi.mailcal_bindings.MailcalApp) : CalendarFocus {
    override fun set(date: LocalDate) = app.setCalendarFocus(date.toString())

    override fun step(layout: CalendarLayout, steps: Int, today: LocalDate): LocalDate =
        LocalDate.parse(app.stepCalendarFocus(layout, steps, today.toString()))
}

/**
 * Which column of its own week [date] sits in, `0` for the first.
 *
 * The grid frames here when it opens, and when the user asks to come home: today is the left edge, so
 * on a Sunday the 3-day shape shows Sunday to Tuesday, across the week boundary.
 *
 * [weekStart] comes from the **core** (`week_start_date`), so this cannot disagree with the columns
 * the core laid out, deriving it from the device locale here is how the two drift apart.
 */
internal fun todayColumn(date: LocalDate, weekStart: LocalDate): Int =
    ChronoUnit.DAYS.between(weekStart, date).toInt().coerceIn(0, DAYS_IN_WEEK - 1)

/**
 * Which column the grid's left edge frames on when it opens or jumps home.
 *
 * A deliberate, cross-platform product decision (kept identical on every client):
 * - **Work week** is framed from the week's *first day*, not today: "work week" means Monday–Friday,
 *   so it always opens on the aligned week start and shows five days, whatever day it is. (Reach the
 *   weekend by scrolling.)
 * - The whole **week** is framed from the week's first day too. The strip has no bound that would
 *   hold it there, so the helper says so: framing on today would open the grid on a week that
 *   **begins** on a Tuesday, the misalignment docs/calendar.md section 3 exists to prevent.
 * - **Day** shows today; **3-day** shows today plus the next two, today at the left edge.
 */
internal fun framingColumn(mode: CalendarMode, today: LocalDate, weekStart: LocalDate): Int =
    if (mode == CalendarMode.WORK_WEEK || mode == CalendarMode.WEEK) 0
    else todayColumn(today, weekStart)

/**
 * Whether the user's locale starts its weeks on Monday.
 *
 * Get this wrong and every column shifts, so the user reads Tuesday's meetings under Monday's
 * heading. Derived from the locale (Monday across Europe, Sunday in the US and much of Asia).
 */
internal fun weekStartsMonday(locale: Locale): Boolean =
    WeekFields.of(locale).firstDayOfWeek == DayOfWeek.MONDAY
