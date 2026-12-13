// The calendar: the header, and the choice of what sits under it, the time grid (CalendarSurface),
// the month, or the agenda. The bottom-navigation host is AppNavScaffold.kt.
//
// The grid is a PULL, not a pushed snapshot. Every other screen here waits for `surfaceChanged` and
// then reads one immutable snapshot slot, but the grid holds several weeks at once (the ones in view
// and their neighbours, so a swipe never stops to build the week it is flinging towards), and one slot
// cannot hold them. Worse, `dispatch` is fire-and-forget on a multi-threaded runtime, so two quick
// swipes would race and the grid could settle on *last* week after the user had already swiped to
// next.
//
// So the client owns the anchor (CalendarPager) and asks the core for exactly the page it wants.
// `Surface.CALENDAR` is demoted to a cache-invalidation signal: it bumps [calendarVersion], which
// re-keys the page pulls. A pull cannot arrive out of order.
//
// The **month** still pages with a `HorizontalPager`; the time grid does not, and has no pager state
// at all. Its days are one strip, and it owns its whole pointer stream, pan and zoom, because several
// handlers reading one finger is not a thing that can be tuned (see CalendarSurfaceGesture).
//
// What the client does NOT decide: which day the week starts on, and whether times read 14:05 or
// 2:05 PM. Those are persisted core settings ([DisplaySettings]), three clients disagreeing about
// them is not a cosmetic bug. What it DOES decide is how tall an hour is, because the core's
// geometry is unit-free and an hour has no height until a client multiplies (see CalendarZoom).
package eu.allodia.mailcal

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.HorizontalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import java.time.LocalDate
import java.time.LocalDateTime
import java.util.Locale
import kotlinx.coroutines.delay
import uniffi.mailcal_bindings.CalendarGroup
import uniffi.mailcal_bindings.CalendarLayout
import uniffi.mailcal_bindings.CalendarPage
import uniffi.mailcal_bindings.CalendarWriteStatus
import uniffi.mailcal_bindings.ControlState
import uniffi.mailcal_bindings.DisplaySettings
import uniffi.mailcal_bindings.EventDetail
import uniffi.mailcal_bindings.EventRow
import uniffi.mailcal_bindings.InvitationResponse
import uniffi.mailcal_bindings.MonthPage
import uniffi.mailcal_bindings.NewEventCalendars
import uniffi.mailcal_bindings.RecipientSuggestions
import uniffi.mailcal_bindings.SeriesEditWarning
import uniffi.mailcal_bindings.TimeFormat
import uniffi.mailcal_bindings.WeekStart


/**
 * The calendar: a header, then the time grid, the month or the agenda list.
 *
 * [pageFor] is the core's page query, passed as a lambda rather than the `MailcalApp` itself so the
 * whole screen can be driven from a JVM test with synthetic pages, nothing here loads the cdylib.
 *
 * [calendarVersion] changes whenever the core signals `Surface.CALENDAR`; it re-keys the page pulls.
 * [clock] is injectable for the same reason: a test pins "now" instead of racing the wall clock.
 */
@Composable
internal fun CalendarScreen(
    pageFor: (from: LocalDate, columns: Int) -> CalendarPage,
    monthFor: (anchor: LocalDate) -> MonthPage,
    // Where a week begins. The CORE owns this, it applies the user's week-start setting, so three
    // clients cannot disagree about which day a week starts on.
    weekStartFor: (LocalDate) -> LocalDate,
    calendarFocus: CalendarFocus? = null,
    // Every calendar under its account, in the core's account order: what the manager lists
    // (`calendar_groups`).
    calendarGroupsFor: () -> List<CalendarGroup>,
    // The calendars a new event can be put on, as the editor's picker lists them
    // (`new_event_calendars`).
    newEventCalendarsFor: () -> NewEventCalendars,
    display: DisplaySettings,
    calendarVersion: Int,
    events: List<EventRow>,
    writeStatus: CalendarWriteStatus,
    activeZoneId: String?,
    palette: List<String>,
    onRefreshCalendar: () -> Unit,
    // The core's word that a calendar refresh someone asked for is running.
    refresh: ControlState = ControlState(enabled = true, running = false),
    onDeleteEvent: (account: String, key: String, occurrence: String?) -> Unit,
    /** Answers a meeting from its detail: the event, the answer, and the reply subject. */
    onRespondToEvent: (account: String, key: String, InvitationResponse, String) -> Unit = { _, _, _, _ -> },
    onCreateEvent: (CreateArgs) -> Unit,
    onUpdateEvent: (UpdateArgs) -> Unit,
    // A drag on the grid: move or resize an event the user owns (`EventIntent.Move`).
    onMoveEvent: (MoveArgs) -> Unit,
    // A synchronous detail pull (App.eventDetail): opens the detail sheet and prefills the editor.
    eventDetailFor: (account: String, key: String, occurrence: String) -> EventDetail?,
    seriesWarningFor: (UpdateArgs) -> SeriesEditWarning?,
    /** The editor's invitee completions, the composer's own. */
    inviteeSuggestionsFor: ((String) -> RecipientSuggestions)? = null,
    /** The scheduling assistant the editor's strip draws; `null` offers none. */
    scheduling: SchedulingHost? = null,
    // The device's IANA zone, so a created timed event is created in it (not UTC).
    deviceZoneId: String,
    onSetVisibleHours: (Int) -> Unit,
    onSetLayout: (CalendarLayout) -> Unit,
    onSetCalendarVisible: (account: String, calendar: String, visible: Boolean) -> Unit,
    onSetCalendarColor: (account: String, calendar: String, hex: String?) -> Unit,
    // Opens Settings straight on the Calendar category, the settings this screen is governed by
    // (first day of the week, default zoom, default calendar) are three taps away from the hub, and
    // the calendar is where a user is standing when they want them.
    onOpenCalendarSettings: () -> Unit = {},
    // The notice card under the calendar's bar, and nothing without one (docs/notices.md rule 2).
    notice: @Composable () -> Unit = {},
    clock: () -> LocalDateTime = { LocalDateTime.now() },
    opensOn: LocalDate? = null, // The day the calendar first opens on; null opens today.
    /** An event whose detail is open when the screen first appears: the meeting screenshot's. */
    initialEvent: EventOpen? = null,
    /** Told once [initialEvent] is on screen, so a later visit to the calendar does not reopen it. */
    onInitialEventShown: () -> Unit = {},
) {
    val ctx = LocalContext.current
    val configuration = LocalConfiguration.current
    val locale = remember(configuration) { formattingLocale(configuration) }
    // The 12/24-hour clock is the user's SETTING, not the device's, so mail and calendar cannot
    // disagree with each other, and neither can two of our clients.
    val use24Hour = display.timeFormat == TimeFormat.TWENTY_FOUR_HOUR

    // The now line and the "back to today" glyph both need a live clock, the core deliberately
    // never sends `now` (it would go stale every 60s and rebuild the page across the FFI forever).
    var now by remember { mutableStateOf(clock()) }
    LaunchedEffect(Unit) {
        while (true) {
            // Tick on the minute boundary rather than every 60s from launch, so the line moves when
            // the clock does.
            delay(60_000L - System.currentTimeMillis() % 60_000L)
            now = clock()
        }
    }
    val today = now.toLocalDate()
    val nowMinutes = now.hour * 60 + now.minute

    // The grid's origin is a WEEK, the unit the core is queried in; the days scroll through it as one
    // strip. Its shape is the core's persisted layout, so the calendar reopens as it was left.
    val opening = opensOn ?: today
    val pager = remember {
        val focus = calendarFocus ?: LocalCalendarFocus(opening)
        CalendarPager(opening, display.layout.toMode(), weekStartFor, focus)
    }
    LaunchedEffect(Unit) { calendarFocus?.set(opening) }
    val pagerState = rememberPagerState(initialPage = CALENDAR_PAGE_ORIGIN) { CALENDAR_PAGE_COUNT }
    // The open editor (create or edit), or null; and the event whose detail is open, or null.
    var editor by remember { mutableStateOf<EventEditorState?>(null) }
    var openEventRef by remember { mutableStateOf(initialEvent) }
    LaunchedEffect(Unit) { if (initialEvent != null) onInitialEventShown() }
    var managing by remember { mutableStateOf(false) }
    // A delete on one **occurrence** of a series, waiting for the same question the drag asks.
    // Nothing is written until it is answered.
    var pendingDelete by remember { mutableStateOf<EventOpen?>(null) }
    // A settled drag on a **repeating** event, waiting for the user to say which occurrences it
    // applies to. The core will not guess, and neither will this: dragging one Tuesday standup is
    // not the same as rewriting every Tuesday to eternity.
    var pendingMove by remember { mutableStateOf<CalendarDragState?>(null) }
    val weekStartsMonday = display.weekStart == WeekStart.MONDAY

    // The grid's whole navigation model, where it is scrolled, how far it is zoomed, and where the strip is.
    // Seeded from the CORE's persisted settings, so the calendar reopens in the shape it was left in,
    // and reopens the same way on every client rather than each one keeping its own idea.
    val surface = remember {
        CalendarSurfaceState(display.visibleHours.toInt(), display.layout.toMode().gridColumns)
    }
    LaunchedEffect(display.visibleHours) { surface.resetHours(display.visibleHours.toInt()) }
    // A shape chosen from the MENU re-seeds the day axis. A pinch does not, it drives `visibleDays`
    // itself, and re-seeding from the mode it settled on would snap the columns back to a whole
    // number mid-gesture. (The first composition is a no-op: the zoom was seeded from the same
    // persisted layout this reads.)
    LaunchedEffect(pager.mode) {
        if (pager.mode.isGrid) surface.resetDays(pager.mode.columns)
    }

    // Which page the user is on. Only the month keeps a `HorizontalPager`; the grid's strip reports the
    // days it rests on instead (`CalendarPager.rest`).
    val currentPageIndex = if (pager.mode.isMonth) pagerState.currentPage else CALENDAR_PAGE_ORIGIN

    // The week offsets the grid pages by, mapped onto dates. Stable across recompositions, the
    // surface holds its painted weeks against it, and a fresh lambda each frame would throw them away
    // and repaint the lot.
    val anchorFor = remember(pager) { { week: Int -> pager.anchorFor(CALENDAR_PAGE_ORIGIN + week) } }

    // The origin moved (a view switch, or "back to today"): the month's pager goes back to its middle.
    // The grid re-frames itself and says so (`onRecentred`), since only it knows a column's width; a
    // shape with no grid has nothing to wait for.
    LaunchedEffect(pager.resetToken) {
        pagerState.scrollToPage(CALENDAR_PAGE_ORIGIN)
        if (!pager.mode.isGrid) pager.recentred()
    }
    LaunchedEffect(currentPageIndex) { pager.settle(currentPageIndex, today) }

    // The month page drives the month's title, and whether "back to today" is worth offering.
    val anchor = pager.anchorFor(currentPageIndex)
    // Every page lists every calendar across every account, so the origin's week answers the manager
    // and "can anything take a new event?" for the grid. The query never touches the store or the
    // network.
    val gridPage = remember(pager.mode, pager.origin, calendarVersion) {
        if (pager.mode.isGrid) pageFor(pager.origin, DAYS_IN_WEEK) else null
    }
    // The month is a different query, and it is also the one view whose title comes from the ANCHOR
    // rather than from the days on screen: a month grid deliberately shows a few days either side, so
    // titling it from its columns would name June for a July page.
    val currentMonth = remember(pager.mode, pager.origin, pager.focus, currentPageIndex, calendarVersion) {
        if (pager.mode.isMonth) monthFor(anchor) else null
    }
    // The days on screen, as the grid last reported them: the title names these and nothing else, at
    // every zoom. Until the grid has reported, the shape's own first days stand in.
    var shown by remember { mutableStateOf<Pair<LocalDate, Int>?>(null) }
    val visibleDays = remember(shown, pager.origin, pager.mode) {
        val (first, count) = shown ?: (pager.origin to pager.mode.gridColumns)
        (0 until count).map { first.plusDays(it.toLong()) }
    }
    val onAgenda = pager.mode == CalendarMode.AGENDA
    val title = when {
        onAgenda -> L10n.nav_calendar(ctx)
        pager.mode.isMonth -> monthTitle(anchor, locale)
        else -> periodTitle(visibleDays, locale)
    }
    // Every page lists every calendar across every account, even when it holds no events, so any
    // page answers both the manager and "can anything take a new event?". The agenda composes no
    // page of its own, so it pulls one just for that list (an in-memory read, like the pulls above).
    val calendars = gridPage?.calendars
        ?: currentMonth?.calendars
        ?: remember(calendarVersion, today) { pageFor(weekStartFor(today), DAYS_IN_WEEK).calendars }

    // The detail of the open event, re-pulled when the calendar changes so an edit refreshes it.
    val openDetail = remember(openEventRef, calendarVersion) {
        openEventRef?.let { eventDetailFor(it.account, it.key, it.occurrenceStart) }
    }
    // A tap on any event, a grid block, an agenda row, a month chip, opens its detail.
    val openEvent: (EventOpen) -> Unit = { openEventRef = it }
    // Where a new event goes, and so the colour a drawn slot wears. The core resolves this, the
    // user's chosen calendar while it exists and can be written to, else the first writable one:
    // so there is no fallback rule here to drift from Settings' idea of the same thing.
    val defaultCalendarRow = remember(calendars) { calendars.firstOrNull { it.isDefault } }
    val calendarGroups = remember(calendarVersion) { calendarGroupsFor() }
    val newEventCalendars = remember(calendarVersion) { newEventCalendarsFor() }
    val defaultCalendar = remember(defaultCalendarRow) {
        defaultCalendarRow?.choice()
    }
    // A slot drawn out on the grid wears the colour of the calendar it is on its way to. Derived from
    // the same row as `defaultCalendar` rather than looked up again, so the block on screen and the
    // calendar the editor opens on cannot drift apart.
    val dark = LocalAppDark.current
    val createSwatch = remember(defaultCalendarRow, dark) { defaultCalendarRow.swatchOrFallback(dark) }

    // The manager, the detail and the editor are opaque Surfaces composed OVER the grid, not
    // windows of their own, so unlike a Dialog or a bottom sheet, nothing hands them the system
    // back press. Unwind them here, topmost first, in the order they are drawn below. Once the grid
    // is bare the handler goes quiet and the press reaches AppNavScaffold, which takes it home.
    BackHandler(enabled = editor != null || openEventRef != null || managing) {
        when {
            editor != null -> editor = null
            openEventRef != null -> openEventRef = null
            else -> managing = false
        }
    }

    var nowRequest by remember { mutableIntStateOf(0) }
    var agendaAtToday by remember { mutableStateOf(true) }
    Column(modifier = Modifier.fillMaxSize()) {
        CalendarHeader(
            title = title,
            mode = pager.mode,
            onModeChange = {
                pager.setMode(it, currentPageIndex, today)
                onSetLayout(it.toLayout())
            },
            today = today,
            // The agenda starts at today, so there the glyph shows once its first row is scrolled off.
            todayVisible = when {
                onAgenda -> agendaAtToday
                pager.mode.isMonth -> anchor.year == today.year && anchor.month == today.month
                else -> today in visibleDays
            },
            writeStatus = writeStatus,
            // New events need somewhere to go: the core's `newEventCalendars`, empty while no
            // calendar on any account takes a write, nothing synced yet included.
            canCreateEvent = newEventCalendars.groups.isNotEmpty(),
            // The grid frames itself on the new focus (`recentreToken`), the only thing that knows how
            // wide a column is, and brings the current time into view (`nowRequest`).
            onBackToToday = {
                pager.focusOn(today)
                nowRequest += 1
            },
            onNewEvent = { editor = EventEditorState.create(defaultCalendar, deviceZoneId, now) },
            onRefresh = onRefreshCalendar,
            refresh = refresh,
            onManageCalendars = { managing = true },
            onOpenCalendarSettings = onOpenCalendarSettings,
        )
        HorizontalDivider()
        notice()
        if (pager.mode.isMonth) {
            HorizontalPager(
                state = pagerState,
                flingBehavior = calendarFlingBehavior(pagerState),
                // The neighbouring months, composed before the swipe rather than during it.
                beyondViewportPageCount = 1,
                modifier = Modifier.weight(1f),
            ) { page ->
                val monthPage = remember(pager.mode, pager.origin, pager.focus, page, calendarVersion) {
                    monthFor(pager.anchorFor(page))
                }
                CalendarMonthGrid(
                    page = monthPage,
                    today = today,
                    locale = locale,
                    weekStartsMonday = weekStartsMonday,
                    onOpenEvent = openEvent,
                    onPickDay = { date -> pager.pick(parseIsoDate(date), page) },
                )
            }
        } else if (onAgenda) {
            AgendaList(
                events = events,
                activeZoneId = activeZoneId,
                use24Hour = use24Hour,
                toTodayRequest = nowRequest,
                onTodayInView = { agendaAtToday = it },
                // An agenda row *is* the series, one row per event, not per occurrence, so a
                // swipe there names no occurrence and removes the whole thing, with nothing to ask.
                onDeleteEvent = { account, key -> onDeleteEvent(account, key, null) },
                onOpenEvent = openEvent,
                modifier = Modifier.weight(1f),
            )
        } else {
            // One canvas, one gesture handler. The hour height is the viewport over the horizon and
            // the column width the viewport over the visible days, so "12 hours, 3 days" means the
            // same span on a phone and a tablet, the cells just get bigger. Both live in the
            // surface's own state, because the core's geometry is unit-free and an hour has no height
            // until a client multiplies.
            CalendarSurface(
                state = surface,
                pageFor = pageFor,
                anchorFor = anchorFor,
                origin = pager.origin,
                calendarVersion = calendarVersion,
                today = today,
                focus = pager.focus,
                weekStart = weekStartFor(pager.focus),
                nowMinutes = nowMinutes,
                use24Hour = use24Hour,
                locale = locale,
                mode = pager.mode,
                recentreToken = pager.resetToken,
                nowRequest = nowRequest,
                onShown = { first, count -> shown = first to count },
                onRest = { first, count -> pager.rest(first, count, today) },
                onRecentred = { pager.recentred() },
                onZoomSettled = { settled ->
                    // Persist only once the fingers lift: a save per frame would push a preference
                    // write across the FFI dozens of times a second.
                    onSetVisibleHours(surface.settledHours())
                    // `setZoom`, NOT `setMode`: the origin must not move, the week stays exactly
                    // where it is, and the columns have just finished changing width.
                    pager.setZoom(settled)
                    onSetLayout(settled.toLayout())
                },
                onOpenEvent = openEvent,
                canCreateEvent = newEventCalendars.groups.isNotEmpty(),
                createSwatch = createSwatch,
                onDrop = { drag ->
                    when {
                        // A slot drawn out on empty grid opens the same editor "New event" does,
                        // prefilled with what the hand actually described.
                        drag.kind == DragKind.CREATE -> {
                            val preview = drag.preview()
                            val date = anchorFor(drag.week).plusDays(preview.day.toLong())
                            editor = EventEditorState.create(
                                default = defaultCalendar,
                                zone = deviceZoneId,
                                now = date.atStartOfDay().plusMinutes(preview.startMinutes.toLong()),
                                minutes = preview.minutes,
                                exact = true,
                            )
                        }
                        // A repeating event has to be asked about before anything is written.
                        drag.asksAboutTheSeries() -> pendingMove = drag
                        else -> drag.moveArgs(thisOccurrenceOnly = false)?.let(onMoveEvent)
                    }
                },
                modifier = Modifier.weight(1f),
            )
        }
    }

    // "This event, or all of them?", the one question a drag on a series must ask, and the reason
    // the core exposes an occurrence token at all. Dismissing writes nothing.
    pendingMove?.let { drag ->
        EventSeriesScopeDialog(
            title = L10n.event_series_scope_title(LocalContext.current),
            onDismiss = { pendingMove = null },
            onThisEvent = {
                drag.moveArgs(thisOccurrenceOnly = true)?.let(onMoveEvent)
                pendingMove = null
            },
            onAllEvents = {
                drag.moveArgs(thisOccurrenceOnly = false)?.let(onMoveEvent)
                pendingMove = null
            },
        )
    }

    // The same question on a delete: removing this Tuesday and cancelling the standup are
    // different requests, and only the user knows which they meant. Dismissing writes nothing.
    pendingDelete?.let { ref ->
        EventSeriesScopeDialog(
            title = L10n.event_series_scope_delete_title(LocalContext.current),
            onDismiss = { pendingDelete = null },
            onThisEvent = {
                onDeleteEvent(ref.account, ref.key, ref.occurrenceStart)
                pendingDelete = null
            },
            onAllEvents = {
                onDeleteEvent(ref.account, ref.key, null)
                pendingDelete = null
            },
        )
    }

    if (managing) {
        CalendarManagerScreen(
            calendarGroups = calendarGroups,
            palette = palette,
            onSetVisible = onSetCalendarVisible,
            onSetColor = onSetCalendarColor,
            onBack = { managing = false },
        )
    }

    // Tapping an event opens its detail; Edit there opens the editor prefilled, Delete removes it.
    openDetail?.let { detail ->
        EventDetailScreen(
            detail = detail,
            calendars = calendars,
            onBack = { openEventRef = null },
            // A decline takes the meeting off the calendar, so the detail goes with it; any other
            // answer leaves it open, and it shows the answer once the server holds it.
            onAnswer = { response, subject ->
                if (response == InvitationResponse.DECLINE) openEventRef = null
                onRespondToEvent(detail.account, detail.key, response, subject)
            },
            saving = writeStatus == CalendarWriteStatus.SAVING,
            onEdit = {
                val row = calendars.firstOrNull { it.account == detail.account && it.id == detail.calendar }
                editor = EventEditorState.edit(
                    detail, row?.name.orEmpty(), meetingChoices = row?.meetingChoices.orEmpty(),
                    canCheckAvailability = row?.canCheckAvailability == true,
                )
                openEventRef = null
            },
            onDelete = {
                openEventRef = null
                // Which occurrence is read off the **detail**, not off the reference that opened
                // it: the detail names what the core actually resolved, so a token gone stale
                // asks nothing and removes the series, which is what its times describe.
                if (detail.occurrenceStart.isNotEmpty()) {
                    pendingDelete = EventOpen(detail.account, detail.key, detail.occurrenceStart)
                } else {
                    onDeleteEvent(detail.account, detail.key, null)
                }
            },
            asksAboutTheSeries = detail.occurrenceStart.isNotEmpty(),
        )
    }

    // The create/edit editor (over the detail, so an Edit lands here). One form, both jobs.
    editor?.let { open ->
        EventEditorScreen(
            editor = open,
            calendars = calendars,
            newEventCalendars = newEventCalendars,
            onCancel = { editor = null },
            onCreate = {
                onCreateEvent(it)
                editor = null
            },
            onUpdate = {
                onUpdateEvent(it)
                editor = null
            },
            warningFor = seriesWarningFor,
            suggestionsFor = inviteeSuggestionsFor,
            scheduling = scheduling,
        )
    }
}
