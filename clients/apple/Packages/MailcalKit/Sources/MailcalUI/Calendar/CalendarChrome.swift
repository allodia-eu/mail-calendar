// The calendar's header: the period title, the shape picker, Today, and the week arrows.
//
// On iPhone and iPad all of it is in the navigation bar, as system toolbar items, with the period
// as the bar's title (CalendarToolbar.swift). On the Mac the window toolbar carries New event, the
// shape picker and the More menu, and the content keeps a row of its own for the period and for
// moving through it.
//
// Where there are arrows (the Mac and an iPad), Today is a labelled button between them at the
// leading end, always shown and never disabled (docs/calendar.md §3): `[‹] [Today] [›] December
// 2026`. Pressed with today already in view it still moves: the focus goes back to today, a time grid
// brings the current time into view, and the agenda scrolls back to today. An iPhone has no room for
// that row beside its title, so it shows today's date in a calendar glyph beside New event instead,
// only while today is out of view: it says where you would land, and is gone once you are there.

import MailcalBindings
import SwiftUI

/// What the header shows and what its controls do, read once by the screen and handed to the
/// toolbar and, on the Mac, to the row above the grid.
struct CalendarHeaderState {
    let title: String
    let mode: CalendarMode
    let today: Date
    /// Whether today is on screen; only a phone's toolbar reads it.
    var todayVisible = true
    let calendar: Calendar
    let writeStatus: CalendarWriteStatus
    let canCreateEvent: Bool
    let onMode: (CalendarMode) -> Void
    let onBackToToday: () -> Void
    let onNewEvent: () -> Void
    /// The calendar manager, on a screen with no pane beside the calendar; nil where the pane is.
    let onManage: (() -> Void)?
    let onRefresh: () -> Void
    /// The calendar refresh the core says is running, drawn on the control that asks for one.
    var refresh: ControlState = .refreshIdle
    let onPrevious: () -> Void
    let onNext: () -> Void

    /// Whether there is a period to step through: the agenda lists from today on and has none, so
    /// arrows there would be buttons that do nothing.
    var hasArrows: Bool { mode != .agenda }

    /// Whether the write badge or the refresh spinner has anything to draw. The iPhone and iPad
    /// toolbar leaves their item out otherwise: an item with nothing in it still draws its glass.
    var hasStatus: Bool { CalendarWriteIndicator.of(writeStatus) != .hidden || refresh.running }

    /// What the arrows step by, said: a month on the month grid, a week everywhere else.
    var previousLabel: String { mode.isMonth ? L10n.calendar_prev_month() : L10n.calendar_prev_week() }
    var nextLabel: String { mode.isMonth ? L10n.calendar_next_month() : L10n.calendar_next_week() }
}

/// The Mac's row above the grid: the period, what the last write did, and moving through time.
struct CalendarHeaderBar: View {
    let state: CalendarHeaderState

    var body: some View {
        HStack(spacing: 8) {
            if state.hasArrows {
                Button(action: state.onPrevious) { Image(systemName: "chevron.left") }
                    .buttonStyle(.borderless)
                    .help(state.previousLabel)
                    .accessibilityLabel(state.previousLabel)
            }
            CalendarTodayButton(state: state).fixedSize()
            if state.hasArrows {
                Button(action: state.onNext) { Image(systemName: "chevron.right") }
                    .buttonStyle(.borderless)
                    .help(state.nextLabel)
                    .accessibilityLabel(state.nextLabel)
            }
            // The title gives way before the button does.
            Text(state.title).font(.headline).lineLimit(1).truncationMode(.tail)
            Spacer(minLength: 8)

            // The result of the user's last create/edit/delete: a spinner while it settles, a
            // check when saved, a tap-to-retry warning when it could not be confirmed. The retry
            // is a refresh, a full sync reconciles the local view (see CalendarWriteStatus).
            CalendarWriteBadge(status: state.writeStatus, onRetry: state.onRefresh)
            if state.refresh.running {
                ProgressView().controlSize(.small)
                    .accessibilityLabel(L10n.action_refreshing())
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
    }
}

/// "Today", which takes the calendar back to today.
struct CalendarTodayButton: View {
    let state: CalendarHeaderState

    var body: some View {
        Button(L10n.calendar_today(), action: state.onBackToToday)
            .help(L10n.calendar_back_to_today())
            .accessibilityLabel(L10n.calendar_back_to_today())
    }
}

/// Today's date in a calendar glyph, which takes the calendar back to today: a phone's Today.
///
/// The system's own numbered symbol (`15.calendar`) where the OS has it: borderless, so it sits in a
/// toolbar's container as the guidelines ask. Before iOS 26 there is no such symbol, and the date is
/// drawn in a box instead.
struct CalendarBackToTodayButton: View {
    let state: CalendarHeaderState

    var body: some View {
        let day = state.calendar.component(.day, from: state.today)
        Button(action: state.onBackToToday) {
            if #available(iOS 26, macOS 26, *) {
                Label(L10n.calendar_back_to_today(), systemImage: "\(day).calendar")
                    .labelStyle(.iconOnly)
            } else {
                Text("\(day)")
                    .font(.caption.weight(.semibold))
                    .frame(width: 22, height: 22)
                    .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(lineWidth: 1.5))
            }
        }
        .help(L10n.calendar_back_to_today())
        .accessibilityLabel(L10n.calendar_back_to_today())
    }
}

/// A shape's name, as the picker and the menu say it.
func calendarModeLabel(_ mode: CalendarMode) -> String {
    switch mode {
    case .day: return L10n.calendar_view_day()
    case .threeDay: return L10n.calendar_view_three_day()
    case .workWeek: return L10n.calendar_view_work_week()
    case .week: return L10n.calendar_view_week()
    case .month: return L10n.calendar_view_month()
    case .agenda: return L10n.calendar_view_agenda()
    }
}
