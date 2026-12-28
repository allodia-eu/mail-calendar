//! The calendar pane on a desktop: the mini month beside the grid and the calendars grouped by
//! account (`docs/calendar-pane.md`).
//!
//! A synchronous pull with arguments, like the grid's page: the client owns where the grid is and
//! what day it is, and the answer comes from the in-memory cache and the preferences, never the
//! store or the network.

use engine_api::{CalendarDate, Provider};
use mailcal_account::CalendarLayout;
use mailcal_rules::calendar::{
    focus::{self, CalendarSeat, Stride},
    pane::{self, CalendarGroup, CalendarPane, CalendarPaneQuery, NewEventCalendars, PaneView},
};

use crate::App;

/// The days a [`CalendarPaneQuery`] names, read from its text: the one place that reads them.
struct QueryDates {
    today: CalendarDate,
    anchor: CalendarDate,
    month: Option<CalendarDate>,
}

impl QueryDates {
    /// A malformed `today` reads as `clock`, a malformed `anchor` as today, and a malformed `month`
    /// follows the grid.
    fn read(query: &CalendarPaneQuery, clock: CalendarDate) -> Self {
        let today = query.today.parse().unwrap_or(clock);
        Self {
            today,
            anchor: query.anchor.parse().unwrap_or(today),
            month: query.month.as_ref().and_then(|month| month.parse().ok()),
        }
    }
}

impl<P: Provider> App<P> {
    /// The calendar pane for the grid `query` describes. `clock` is the day to draw when the query
    /// names none that can be read.
    #[must_use]
    pub fn calendar_pane(&self, query: &CalendarPaneQuery, clock: CalendarDate) -> CalendarPane {
        let dates = QueryDates::read(query, clock);
        let view = match query.layout {
            CalendarLayout::Day
            | CalendarLayout::ThreeDay
            | CalendarLayout::WorkWeek
            | CalendarLayout::Week => PaneView::Days {
                from: dates.anchor,
                columns: query.columns,
            },
            CalendarLayout::Month => PaneView::Month {
                anchor: dates.anchor,
            },
            CalendarLayout::Agenda => PaneView::Agenda,
        };
        let mut month = pane::mini_month(
            &view,
            dates.today,
            dates.month,
            self.display_settings().week_start.starts_monday(),
        );
        if let Some(focus) = self.focus_date().map(|focus| focus.to_string()) {
            for day in month.weeks.iter_mut().flat_map(|week| week.days.iter_mut()) {
                day.is_focus = day.date == focus;
            }
        }
        CalendarPane {
            month,
            groups: self.calendar_groups(),
        }
    }

    /// Where pressing `date` in the mini month puts the grid drawing `layout` ([`focus::seat`]).
    #[must_use]
    pub fn calendar_seat(&self, date: CalendarDate, layout: CalendarLayout) -> CalendarSeat {
        let starts_monday = self.display_settings().week_start.starts_monday();
        focus::seat(date, layout, starts_monday)
    }

    /// Every calendar grouped under its account, in the account order; what the pane lists and
    /// what a phone's manager and a calendar picker group by.
    #[must_use]
    pub fn calendar_groups(&self) -> Vec<CalendarGroup> {
        let rows = self.calendars();
        let prefs = self
            .calendar_prefs
            .lock()
            .expect("calendar-prefs mutex poisoned");
        pane::groups(rows, |account| prefs.group_expanded(account))
    }

    /// The calendars a new event can be put on, under their accounts: Settings' default calendar
    /// and every editor's calendar picker.
    #[must_use]
    pub fn new_event_calendars(&self) -> NewEventCalendars {
        pane::new_event_calendars(self.calendar_groups())
    }

    /// Opens or shuts one account's group in the calendar pane, and persists it. Waits on nothing:
    /// the file is written behind.
    pub fn set_calendar_group_expanded(&self, account: &str, expanded: bool) {
        let changed = self
            .calendar_prefs
            .lock()
            .expect("calendar-prefs mutex poisoned")
            .set_group_expanded(account, expanded);
        if changed {
            self.calendar.resignal();
        }
    }
}

/// The calendar's **focus date**: the one day every view is drawn around, held here so four
/// clients cannot disagree about where the week opened from a paged month lands
/// (`docs/calendar.md`, "The focus date").
///
/// It is not persisted: a launch opens on today. A client sets it when the person picks a day (the
/// mini month, a month cell, Today, a day's heading) and moves it with [`App::step_calendar_focus`]
/// on previous and next, then draws the period [`App::calendar_seat`] gives for it.
impl<P: Provider> App<P> {
    /// The focus date, or `today` until a client has set one.
    #[must_use]
    pub fn calendar_focus(&self, today: CalendarDate) -> CalendarDate {
        self.focus_date().unwrap_or(today)
    }

    /// Puts the focus on `date`.
    pub fn set_calendar_focus(&self, date: CalendarDate) {
        self.calendar_cache
            .lock()
            .expect("calendar cache poisoned")
            .focus = Some(date);
    }

    /// Moves the focus `steps` periods of `layout` (negative steps go back) and returns where it
    /// landed: a week or a month that holds `today` lands on today itself ([`focus::step`]). The
    /// agenda shows no period, so it leaves the focus where it is.
    pub fn step_calendar_focus(
        &self,
        layout: CalendarLayout,
        steps: i32,
        today: CalendarDate,
    ) -> CalendarDate {
        let Some(stride) = Stride::of(layout) else {
            return self.calendar_focus(today);
        };
        let starts_monday = self.display_settings().week_start.starts_monday();
        let mut cache = self.calendar_cache.lock().expect("calendar cache poisoned");
        let landed = focus::step(
            cache.focus.unwrap_or(today),
            stride,
            steps,
            today,
            starts_monday,
        );
        cache.focus = Some(landed);
        landed
    }

    pub(crate) fn focus_date(&self) -> Option<CalendarDate> {
        self.calendar_cache
            .lock()
            .expect("calendar cache poisoned")
            .focus
    }
}

#[cfg(test)]
#[path = "calendar_pane_tests.rs"]
mod tests;
