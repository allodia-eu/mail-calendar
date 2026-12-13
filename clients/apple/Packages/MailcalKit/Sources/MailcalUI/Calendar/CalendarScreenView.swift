// The calendar screen: a header, then the time grid, the month, or the agenda.
//
// A page is a **week**, and that is now only what the core is queried in: the grid's own horizontal
// axis is one continuous strip of days that runs straight through a week boundary
// (`CalendarStrip`, and CalendarScreenView.Grid.swift for what a gesture does to it). The zoom
// decides how many columns are on screen. Day, three-day and week are therefore three ZOOM LEVELS of
// one grid, not three views: the days never move, only their width changes.

import Combine
import MailcalBindings
import SwiftUI

/// A delete on one occurrence of a **repeating** event, held until the user says whether they
/// meant that occurrence or the series. Nothing is removed until they answer.
struct PendingSeriesDelete: Identifiable {
    let id = UUID()
    let account: String
    let key: String
    /// The occurrence the user opened, sent on *This event*, withheld on *All events*.
    let occurrence: String
}

/// The event whose detail sheet is open, its account + key, made Identifiable for `.sheet(item:)`.
struct EventRefID: Identifiable, Hashable {
    let account: String
    let key: String
    /// The occurrence the user opened, as the surface that drew it gave it, or empty when there
    /// is none to name, a one-off event, or an agenda row, which lists the series rather than
    /// any one of its occurrences. Non-empty is what makes a delete **ask** first.
    let occurrence: String
    var id: String { "\(account):\(key):\(occurrence)" }

    /// Whether a write from here has to ask *This event · All events* first, mirrors
    /// `CalendarDragState.asksAboutTheSeries`, because it is the same question.
    var asksAboutTheSeries: Bool { !occurrence.isEmpty }
}

struct CalendarScreenView: View {
    var model: MailboxModel

    @State var pager: CalendarPager?
    /// The page the **month** is on. The time grid has no pages: it has a strip (`CalendarStrip`).
    @State var page = 0
    /// Where the time grid is. An object rather than state of this view, so a frame of motion
    /// re-evaluates the grid and not this screen (`CalendarGridPosition`).
    @State var position: CalendarGridPosition
    @State private var now = ShowcaseMode.now ?? Date()
    @State private var managing = false
    /// The day a pressed mini-month day framed the grid on; nil frames today.
    @State var seatDay: Date?
    /// Bumped whenever the grid should frame itself on today again: a shape from the menu, and
    /// "back to today". `CalendarGridContent` watches it.
    @State var recentreToken = 0
    /// Whether the agenda's first row, today's, is at the top of the list.
    @State var agendaAtToday = true
    /// The open editor (create or edit), or nil; and the event whose detail is open, or nil.
    @State private var editor: EventEditorState?
    @State var openEvent: EventRefID?
    /// A settled drag on a **repeating** event, waiting for the user to say which occurrences it
    /// applies to. Nothing is written until they do, and dismissing writes nothing at all.
    @State private var pendingMove: CalendarDragState?
    /// A delete on one occurrence, waiting on the same question. Held apart from the drag because
    /// the two are presented differently, see the alert below.
    @State private var pendingDelete: PendingSeriesDelete?
    #if os(iOS)
        /// Whether the toolbar has room for the shape picker and the week arrows.
        @Environment(\.horizontalSizeClass) private var horizontalSizeClass
    #else
        /// The flyout, the peek and the editor window (docs/event-editor.md).
        @Environment(EventSurfaces.self) var surfaces: EventSurfaces?
        @Environment(\.openWindow) var openWindow
    #endif

    private let tick = Timer.publish(every: 60, on: .main, in: .common).autoconnect()

    /// Seeds the zoom from the **core's persisted settings before the first render**, rather than
    /// letting it default and re-seeding in `onAppear`.
    ///
    /// `recentre` computes both offsets from the geometry of the frame it runs on. Defaulting here
    /// and correcting later means the very first frame is laid out at a horizon and a column count
    /// the user never chose, so the grid is framed against geometry that is about to change, and
    /// the offsets it produced are then wrong for the grid the user actually sees. The clamp in
    /// `CalendarGridView` is the net under that; this stops the fall.
    init(model: MailboxModel) {
        self.model = model
        let settings = model.displaySettings
        let position = CalendarGridPosition(
            zoom: CalendarZoom(
                visibleHours: Int(settings.visibleHours),
                visibleDays: settings.layout.mode.gridColumns
            )
        )
        // Today's column before the first render, against the origin the first render uses, so a
        // phone's first frame already knows whether "back to today" belongs in the toolbar.
        let today = ShowcaseMode.now ?? Date()
        position.todayColumn = model.gridCalendar.dateComponents(
            [.day], from: model.weekStart(of: today), to: model.gridCalendar.startOfDay(for: today)
        ).day
        _position = State(initialValue: position)
    }

    var body: some View {
        let calendar = model.gridCalendar
        let today = now
        // The fallback is the shape the core persisted, not a literal: `seed` has not run on the
        // first evaluation, and a hardcoded mode renders one frame in a shape the user did not
        // choose, with `recentre` measuring against it.
        let pager = pager ?? seatedPager(
            model.calendarLayout.mode,
            focus: model.calendarFocus.flatMap { parseISODate($0, calendar: calendar) } ?? today,
            calendar: calendar
        )
        // A grid has no page: its anchor is whichever week the strip's left edge is in, which
        // moves as the user scrolls and moves the grid by exactly nothing when it does.
        let anchor = pager.anchor(forPage: pager.mode.isGrid ? position.anchorWeek : page)

        let header = CalendarHeaderState(
            title: title(pager: pager, anchor: anchor, calendar: calendar),
            mode: pager.mode,
            today: today,
            // Read only where a phone's toolbar asks, so the Mac and the iPad never re-evaluate
            // this screen as today's column crosses the edge.
            todayVisible: toolbarIsRegular || todayVisible(pager: pager, anchor: anchor, calendar: calendar),
            calendar: calendar,
            writeStatus: model.calendarWriteStatus,
            canCreateEvent: !model.newEventCalendars().groups.isEmpty,
            onMode: { setMode($0, calendar: calendar) },
            onBackToToday: { backToToday(today: today) },
            onNewEvent: {
                #if os(macOS)
                    newEventFlyout(today: today)
                #else
                    let def = model.newEventCalendars().groups.lazy.flatMap(\.calendars)
                        .first { $0.isDefault }.map(\.choice)
                    editor = EventEditorState.create(default: def, zone: TimeZone.current.identifier, now: today)
                #endif
            },
            onManage: toolbarIsRegular ? nil : { managing = true },
            onRefresh: { model.refreshCalendar() },
            refresh: model.syncProgress?.requestedRefresh.calendar ?? .refreshIdle,
            onPrevious: { step(-1, mode: pager.mode, today: today) },
            onNext: { step(1, mode: pager.mode, today: today) }
        )

        VStack(spacing: 0) {
            #if os(macOS)
                CalendarHeaderBar(state: header)
                Divider()
            #endif
            content(pager: pager, anchor: anchor, calendar: calendar, today: today)
                .movesThroughTime { step($0, mode: pager.mode, today: today) }
        }
        #if os(iOS)
            // The period is the bar's title (Apple's Human Interface Guidelines, "Toolbars": a
            // title says where you are); the tab already says this is the calendar.
            .navigationTitle(header.title)
        #endif
        .calendarToolbar(header, regular: toolbarIsRegular,
                         covered: managing || openEvent != nil || editor != nil || pendingMove != nil
                             || detailOpen)
        .onAppear {
            seed(calendar: calendar, today: today)
            if let opening = model.showcaseOpeningEvent {
                model.showcaseOpeningEvent = nil
                openShowcaseEvent(opening)
            }
        }
        #if os(macOS)
            .onChange(of: model.calendarVersion, initial: true) { continueShowcaseEdit() }
        #endif
        .onReceive(tick) { now = ShowcaseMode.now ?? $0 }
        .onChange(of: paneGrid(pager, calendar), initial: true) { model.calendarPaneState.follow($1) }
        .onChange(of: model.calendarSeatRequest) { applySeat($1, calendar: calendar) }
        .onChange(of: position.restingDay) { settleFocus(restingDay: $1, today: today) }
        .onChange(of: todayColumn(pager: pager, calendar: calendar), initial: true) { _, column in
            position.todayColumn = column
        }
        .onChange(of: model.displaySettings.visibleHours) { _, hours in
            position.zoom.resetHours(Int(hours))
            // A horizon arriving from the core (or changed in Settings) resizes the content under
            // the hour offset. While the grid is still the app's to frame, that is a re-frame.
            if !position.held { recentreToken += 1 }
        }
        .sheet(isPresented: $managing) {
            CalendarManagerView(model: model)
        }
        // Tap an event -> its detail; Edit there opens the editor prefilled, Delete removes it.
        .sheet(item: detailBinding) { ref in
            // Read again whenever the calendar changes, so an answer given from the detail shows
            // once the server holds it.
            let _ = model.calendarVersion
            if let detail = model.eventDetail(ref.account, ref.key, ref.occurrence) {
                EventDetailView(
                    detail: detail,
                    calendars: currentCalendars(pager: pager, anchor: anchor),
                    onEdit: {
                        let row = currentCalendars(pager: pager, anchor: anchor)
                            .row(account: detail.account, calendar: detail.calendar)
                        editor = EventEditorState.edit(
                            detail, calendarName: row?.name ?? "",
                            meetingChoices: row?.meetingChoices ?? []
                        )
                        openEvent = nil
                    },
                    onDelete: {
                        openEvent = nil
                        delete(detail)
                    },
                    scoped: scopedDetailActions(ref),
                    asksAboutTheSeries: !detail.occurrenceStart.isEmpty,
                    use24Hour: model.use24Hour,
                    // A decline takes the meeting off the calendar, so the detail goes with it; any
                    // other answer leaves it open.
                    onAnswer: { response, subject in
                        if response == .decline { openEvent = nil }
                        model.respondToEvent(detail.account, detail.key, response, replySubject: subject)
                    },
                    saving: model.calendarWriteStatus == .saving
                )
            }
        }
        // The create/edit editor on an iPhone and an iPad. One form, both jobs. A Mac opens the
        // flyout and the editor window instead (docs/event-editor.md).
        //
        // `sheetItemBinding` for both halves of the presentation lifecycle: the read falls back to
        // the value `.sheet(item:)` handed us, because SwiftUI evaluates this closure on the frame
        // where `editor` has just been cleared and a `Binding($editor)!` traps there (which is what
        // made "Edit" kill the app); and the write refuses to run once `editor` is nil, because the
        // dismissing content still writes and handing that value back re-presented the sheet.
        #if os(iOS)
        .sheet(item: $editor) { presented in
            EventEditorView(
                editor: sheetItemBinding($editor, presented: presented),
                calendars: currentCalendars(pager: pager, anchor: anchor),
                offered: model.newEventCalendars(),
                onCancel: { editor = nil },
                onCreate: { model.createEvent($0); editor = nil },
                onUpdate: { model.updateEvent($0); editor = nil },
                warningFor: { model.seriesEditWarning($0) },
                suggestionsFor: model.recipientSuggestions,
                model: model
            )
        }
        #endif
        // "This event, or all of them?", the one question a drag on a series must ask, and the
        // reason the core exposes an occurrence token at all. Cancelling writes nothing.
        .confirmationDialog(
            L10n.event_series_scope_title(),
            isPresented: Binding(get: { pendingMove != nil }, set: { if !$0 { pendingMove = nil } }),
            titleVisibility: .visible
        ) {
            Button(L10n.event_series_scope_this()) {
                if let args = pendingMove?.moveArgs(thisOccurrenceOnly: true) { model.moveEvent(args) }
                pendingMove = nil
            }
            Button(L10n.event_series_scope_all()) {
                if let args = pendingMove?.moveArgs(thisOccurrenceOnly: false) { model.moveEvent(args) }
                pendingMove = nil
            }
            Button(L10n.action_cancel(), role: .cancel) { pendingMove = nil }
        }
        // The same question on a delete, and an `alert` rather than a confirmation dialog for the
        // reason `EventDetailView`'s own delete confirmation is one: iPadOS draws a confirmation
        // dialog as a popover, and a popover drops the `.cancel`-role button, which would leave a
        // destructive question with no way out. `presenting:` so the buttons act on the delete the
        // alert was raised for.
        .alert(
            L10n.event_series_scope_delete_title(),
            isPresented: Binding(
                get: { pendingDelete != nil }, set: { if !$0 { pendingDelete = nil } }
            ),
            presenting: pendingDelete
        ) { pending in
            Button(L10n.event_series_scope_this(), role: .destructive) {
                model.deleteEvent(pending.account, pending.key, occurrence: pending.occurrence)
                pendingDelete = nil
            }
            Button(L10n.event_series_scope_all(), role: .destructive) {
                model.deleteEvent(pending.account, pending.key)
                pendingDelete = nil
            }
            Button(L10n.action_cancel(), role: .cancel) { pendingDelete = nil }
        }
    }

    private var toolbarIsRegular: Bool {
        #if os(iOS)
            horizontalSizeClass == .regular
        #else
            true
        #endif
    }

    /// Whether today is on screen, which decides whether a phone shows "back to today".
    private func todayVisible(pager: CalendarPager, anchor: Date, calendar: Calendar) -> Bool {
        switch pager.mode {
        case .agenda: return agendaAtToday
        case .month: return calendar.isDate(anchor, equalTo: now, toGranularity: .month)
        default: return position.todayInView
        }
    }

    /// Today's column, counted from the origin week's first day, which the grid position judges "in
    /// view" against.
    private func todayColumn(pager: CalendarPager, calendar: Calendar) -> Int? {
        calendar.dateComponents([.day], from: pager.anchor(forPage: 0), to: calendar.startOfDay(for: now)).day
    }

    /// Opens an event: its peek on a Mac, its detail sheet elsewhere.
    func open(_ ref: EventRefID) {
        #if os(macOS)
            surfaces?.showPeek(ref)
        #else
            openEvent = ref
        #endif
    }

    /// Deletes an event, asking first when the user opened one occurrence of a series.
    ///
    /// Which occurrence is read off the **detail**, not off the reference that opened it: the
    /// detail names what the core actually resolved, so a token that has gone stale asks nothing
    /// and removes the series, which is what its times say it is describing.
    private func delete(_ detail: EventDetail) {
        guard !detail.occurrenceStart.isEmpty else {
            model.deleteEvent(detail.account, detail.key)
            return
        }
        pendingDelete = PendingSeriesDelete(
            account: detail.account, key: detail.key, occurrence: detail.occurrenceStart
        )
    }

    /// A drag on the grid settled: create the slot it drew, move what it held, or, on a repeating
    /// event, ask which occurrences it meant before writing anything.
    func drop(_ drag: CalendarDragState, week: Int, pager: CalendarPager) {
        let anchor = pager.anchor(forPage: week)
        if drag.kind == .create {
            #if os(macOS)
                createFlyout(drag, anchor: anchor)
            #else
                let preview = drag.preview()
                let days = model.calendarPage(from: anchor, columns: daysInWeek)?.days ?? []
                let cals = currentCalendars(pager: pager, anchor: anchor)
                let def = cals.first { $0.isDefault }
                    .map(\.choice)
                guard
                    preview.day >= 0, preview.day < days.count,
                    let date = parseISODate(days[preview.day].date, calendar: Calendar.current)
                else { return }
                editor = EventEditorState.create(
                    default: def,
                    zone: TimeZone.current.identifier,
                    // The user drew the time out by hand, so it is taken verbatim, rounding a
                    // start they described to the next whole hour would throw the gesture away.
                    now: date.addingTimeInterval(TimeInterval(preview.startMinutes) * 60),
                    minutes: preview.minutes,
                    exact: true
                )
            #endif
            return
        }
        // The core will not guess whether one occurrence or a whole series was meant, and neither
        // will this: dragging one Tuesday standup is not the same as rewriting every Tuesday.
        if drag.asksAboutTheSeries {
            pendingMove = drag
        } else if let args = drag.moveArgs(thisOccurrenceOnly: false) {
            model.moveEvent(args)
        }
    }

    // MARK: - Content

    @ViewBuilder
    private func content(
        pager: CalendarPager, anchor: Date, calendar: Calendar, today: Date
    ) -> some View {
        switch pager.mode {
        case .agenda:
            CalendarAgendaList(model: model, onOpen: open, todayToken: recentreToken,
                               onAtToday: { agendaAtToday = $0 })
        case .month:
            if let month = model.monthPage(anchor: anchor) {
                CalendarMonthView(
                    page: month,
                    today: today,
                    calendar: calendar,
                    weekStartsMonday: model.weekStartsMonday,
                    use24Hour: model.use24Hour,
                    onOpen: open,
                    onFocus: { date in
                        pickDay(date, calendar: calendar)
                        #if os(macOS)
                        dayFlyout(date)
                        #endif
                    }
                )
                .id(model.calendarVersion)
                .monthSwipe { step($0, mode: .month, today: today) }
            }
        default:
            CalendarGridContent(
                model: model,
                pager: pager,
                calendar: calendar,
                today: today,
                framedDay: seatDay,
                nowMinutes: nowMinutes(calendar: calendar),
                position: position,
                recentreToken: recentreToken,
                onOpen: open,
                onDrop: { drag, week in drop(drag, week: week, pager: pager) },
                onSettleZoom: settleZoom
            )
        }
    }

    // MARK: - State

    /// The fingers lifted. Persist both axes, and snap the columns onto a rung.
    ///
    /// Snapping is not cosmetic: the page always holds all seven days, so a column count that does
    /// not divide the week leaves part of it hanging off the side of the screen, and that overhang
    /// is a scroll that competes with the gesture above it. It snaps to the settled *level's*
    /// columns rather than to `settledDays`, because a pinch outwards from the week lands on ~6.4,
    /// which rounds to 6 while the level it maps to is the whole week, of 7.
    func settleZoom() {
        position.held = true
        model.setVisibleHours(UInt8(clamping: position.zoom.settledHours))
        position.zoom.settleDays()
        let settled = modeForColumns(position.zoom.settledDays)
        setZoomMode(settled)
        model.setCalendarLayout(settled.layout)
        // A pinch is an input like any other, so it comes to rest on a day too. The columns have
        // just changed width, so wherever the fingers left the strip is almost never a column edge.
        withAnimation(.easeOut(duration: 0.2)) { position.strip.weeks = position.strip.nearestDay }
    }

    private func seed(calendar: Calendar, today: Date) {
        // Both axes come from the CORE's persisted settings, so the calendar reopens exactly as it
        // was left, and reopens the same way on the phone. The default is the whole week, which is
        // not an arbitrary preference: a page IS a week, so any narrower shape leaves the rest of it
        // hanging off the side of the screen.
        let mode = model.calendarLayout.mode
        if pager == nil {
            let focus = model.openingCalendarFocus(today: today)
            pager = seatedPager(mode, focus: focus, calendar: calendar)
            seatDay = focus
        }
        position.zoom.resetHours(Int(model.displaySettings.visibleHours))
        position.zoom.resetDays(mode.gridColumns)
    }

    /// A settled pinch: change the zoom level WITHOUT moving the origin. The week stays exactly where
    /// it is; the columns just finished changing width.
    private func setZoomMode(_ next: CalendarMode) {
        guard var current = pager, current.mode != next else { return }
        current.setZoom(next)
        pager = current
    }

    func nowMinutes(calendar: Calendar) -> Int {
        let parts = calendar.dateComponents([.hour, .minute], from: now)
        return (parts.hour ?? 0) * 60 + (parts.minute ?? 0)
    }

    private func title(pager: CalendarPager, anchor: Date, calendar: Calendar) -> String {
        switch pager.mode {
        case .agenda:
            return L10n.nav_calendar()
        case .month:
            return monthTitle(anchor, calendar: calendar)
        default:
            let days = (0..<daysInWeek).compactMap {
                calendar.date(byAdding: .day, value: $0, to: anchor)
            }
            return periodTitle(days: days, calendar: calendar)
        }
    }

    func currentCalendars(pager: CalendarPager, anchor: Date) -> [CalendarRow] {
        if pager.mode.isMonth {
            return model.monthPage(anchor: anchor)?.calendars ?? []
        }
        return model.calendarPage(from: anchor, columns: daysInWeek)?.calendars ?? []
    }
}
