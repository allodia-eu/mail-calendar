//! Pure calendar navigation and dialog state owned by the Relm4 model.

use mailcal_bindings::{
    CalendarLayout, CalendarPage, CalendarSnapshot, CalendarWriteStatus, EventDraft, EventDraftAt,
    EventEditScope, MailcalApp, MonthPage, TimeFormat,
};
use time::Date;

pub(crate) use super::reference::{DeleteRequest, EventIdentity};
use super::{
    date::{
        add_days, date_heading, month_title, now_in, parse_date, period_title, today, today_in,
    },
    drag::CreateSlot,
    editor::EventDetails,
};

/// The six shapes selectable from the calendar header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CalendarMode {
    Day,
    ThreeDay,
    WorkWeek,
    Week,
    Month,
    Agenda,
}

impl CalendarMode {
    pub(super) const fn columns(self) -> usize {
        match self {
            Self::Day => 1,
            Self::ThreeDay => 3,
            Self::WorkWeek => 5,
            Self::Week => 7,
            Self::Month | Self::Agenda => 0,
        }
    }

    pub(super) const fn is_grid(self) -> bool {
        matches!(
            self,
            Self::Day | Self::ThreeDay | Self::WorkWeek | Self::Week
        )
    }

    pub(crate) const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Day,
            1 => Self::ThreeDay,
            2 => Self::WorkWeek,
            4 => Self::Month,
            5 => Self::Agenda,
            _ => Self::Week,
        }
    }

    pub(super) const fn layout(self) -> CalendarLayout {
        match self {
            Self::Day => CalendarLayout::Day,
            Self::ThreeDay => CalendarLayout::ThreeDay,
            Self::WorkWeek => CalendarLayout::WorkWeek,
            Self::Week => CalendarLayout::Week,
            Self::Month => CalendarLayout::Month,
            Self::Agenda => CalendarLayout::Agenda,
        }
    }
}

impl From<&CalendarLayout> for CalendarMode {
    fn from(layout: &CalendarLayout) -> Self {
        match layout {
            CalendarLayout::Day => Self::Day,
            CalendarLayout::ThreeDay => Self::ThreeDay,
            CalendarLayout::WorkWeek => Self::WorkWeek,
            CalendarLayout::Week => Self::Week,
            CalendarLayout::Month => Self::Month,
            CalendarLayout::Agenda => Self::Agenda,
        }
    }
}

/// One open surface over the calendar. The generation lets GTK open it exactly once across model
/// renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CalendarDialog {
    /// The popover beside an event a click opened.
    Peek(EventDetails),
    /// The detail window the peek expands into.
    Detail(EventDetails),
    /// The quick-create flyout beside a drawn slot or the New event button.
    QuickCreate(EventDraft),
    /// The editor window.
    Editor(EventDraft),
    ConfirmDelete(DeleteRequest),
}

/// Calendar state; GTK reads it but never mutates it directly.
pub(crate) struct CalendarModel {
    pub(super) mode: CalendarMode,
    pub(super) focus: Date,
    pub(super) week_anchor: Date,
    pub(super) page: CalendarPage,
    pub(super) month: MonthPage,
    pub(super) agenda: CalendarSnapshot,
    pub(super) visible_hours: u8,
    pub(super) use_24_hour: bool,
    /// The app's active display zone. Held rather than fetched per render because the invitation
    /// card reads it too, and the card is drawn from the *mail* side; where there may be no
    /// calendar page yet to take a zone from (mail syncs before calendars).
    zone: String,
    pub(super) write_status: CalendarWriteStatus,
    pub(super) all_day_expanded: bool,
    pub(super) dialog: Option<CalendarDialog>,
    pub(super) dialog_generation: u64,
    /// Whether any calendar can take a new event, as the core offers them.
    pub(super) can_create: bool,
    /// An event to open beside its block once the grid draws it, which only the showcase asks.
    pub(super) open_when_drawn: Option<EventIdentity>,
}

impl CalendarModel {
    pub(crate) fn new(app: Option<&MailcalApp>) -> Self {
        let today = today();
        let Some(app) = app else {
            return Self::empty(today);
        };
        let zone = app.timezone_settings().active;
        let today = today_in(&zone);
        app.set_calendar_focus(today.to_string());
        let settings = app.display_settings();
        let mode = CalendarMode::from(&settings.layout);
        #[cfg(any(debug_assertions, feature = "dev-harness"))]
        let mode = if let Ok(value) = std::env::var("MAILCAL_CALENDAR_VIEW") {
            match value.as_str() {
                "day" => CalendarMode::Day,
                "three-day" => CalendarMode::ThreeDay,
                "work-week" => CalendarMode::WorkWeek,
                "month" => CalendarMode::Month,
                "agenda" => CalendarMode::Agenda,
                _ => CalendarMode::Week,
            }
        } else {
            mode
        };
        let week_anchor = align_week(app, today);
        Self {
            mode,
            focus: today,
            week_anchor,
            page: app.calendar_range(
                week_anchor.to_string(),
                range_columns(mode, today, week_anchor),
            ),
            month: app.month_page(today.to_string()),
            agenda: app.calendar_list(),
            visible_hours: settings.visible_hours,
            use_24_hour: matches!(settings.time_format, TimeFormat::TwentyFourHour),
            zone,
            write_status: app.calendar_write_status(),
            all_day_expanded: false,
            dialog: None,
            dialog_generation: 0,
            can_create: !app.new_event_calendars().groups.is_empty(),
            open_when_drawn: None,
        }
    }

    pub(super) fn empty(today: Date) -> Self {
        Self {
            mode: CalendarMode::Week,
            focus: today,
            week_anchor: today,
            page: CalendarPage {
                days: Vec::new(),
                timed: Vec::new(),
                all_day: Vec::new(),
                all_day_lanes: 0,
                timezone: String::new(),
                calendars: Vec::new(),
                is_materialized: false,
            },
            month: MonthPage {
                cells: Vec::new(),
                timezone: String::new(),
                calendars: Vec::new(),
                is_materialized: false,
            },
            agenda: CalendarSnapshot {
                events: Vec::new(),
                timezone: String::new(),
            },
            visible_hours: 12,
            use_24_hour: true,
            zone: String::new(),
            write_status: CalendarWriteStatus::Idle,
            all_day_expanded: false,
            dialog: None,
            dialog_generation: 0,
            can_create: false,
            open_when_drawn: None,
        }
    }

    pub(crate) fn refresh(&mut self, app: &MailcalApp) {
        self.week_anchor = align_week(app, self.focus);
        self.page = app.calendar_range(self.week_anchor.to_string(), self.range_columns());
        self.month = app.month_page(self.focus.to_string());
        self.agenda = app.calendar_list();
        self.can_create = !app.new_event_calendars().groups.is_empty();
        if let Some(CalendarDialog::Detail(detail)) = &mut self.dialog
            && let Some(fresh) = detail.reread(app)
        {
            *detail = fresh;
        }
    }

    pub(crate) fn refresh_settings(&mut self, app: &MailcalApp) {
        let settings = app.display_settings();
        self.zone = app.timezone_settings().active;
        self.visible_hours = settings.visible_hours;
        self.use_24_hour = matches!(settings.time_format, TimeFormat::TwentyFourHour);
        self.week_anchor = align_week(app, self.focus);
        self.page = app.calendar_range(self.week_anchor.to_string(), self.range_columns());
    }

    pub(crate) fn refresh_write_status(&mut self, app: &MailcalApp) {
        self.write_status = app.calendar_write_status();
    }

    /// The zone every instant on screen is localised into; the calendar's, so the invitation card
    /// and the grid cannot disagree about when a meeting is.
    pub(crate) fn display_zone(&self) -> &str {
        &self.zone
    }

    /// The app's 12/24-hour **setting**, not the locale's default: mail and calendar must not
    /// disagree about whether it is 14:05 or 2:05 PM (`docs/timestamps.md`).
    pub(crate) const fn uses_24_hour(&self) -> bool {
        self.use_24_hour
    }

    /// The calendar write currently settling; what the invitation card's respond row reports.
    pub(crate) const fn write_status(&self) -> CalendarWriteStatus {
        self.write_status
    }

    pub(crate) fn set_mode(&mut self, app: &MailcalApp, mode: CalendarMode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.all_day_expanded = false;
        // The focus stays where it is: the view drawn is the one around it ("The focus date").
        if mode.is_grid() {
            self.week_anchor = align_week(app, self.focus);
        }
        crate::ui::preference::set(
            app,
            mailcal_bindings::PreferenceIntent::SetCalendarLayout {
                layout: mode.layout(),
            },
        );
        self.refresh(app);
    }

    pub(crate) fn toggle_all_day(&mut self) {
        self.all_day_expanded.toggle();
    }

    pub(crate) fn visible_day_range(&self) -> (usize, usize) {
        let columns = self.mode.columns();
        if columns == 0 {
            return (0, 0);
        }
        let focus_index = (self.focus - self.week_anchor).whole_days().clamp(0, 6);
        let focus_index = usize::try_from(focus_index).unwrap_or(0);
        let start = match self.mode {
            CalendarMode::Day | CalendarMode::ThreeDay => focus_index,
            _ => 0,
        };
        (start, columns)
    }

    fn range_columns(&self) -> u32 {
        range_columns(self.mode, self.focus, self.week_anchor)
    }

    pub(super) fn period_title(&self) -> String {
        match self.mode {
            CalendarMode::Month => month_title(self.focus),
            CalendarMode::Agenda => crate::l10n::calendar_view_agenda().to_owned(),
            _ => {
                let (start, columns) = self.visible_day_range();
                let first = add_days(self.week_anchor, i64::try_from(start).unwrap_or(0));
                let last = add_days(first, i64::try_from(columns.saturating_sub(1)).unwrap_or(0));
                if first == last {
                    format!("{} · {}", date_heading(first), month_title(first))
                } else {
                    format!(
                        "{} – {} · {}",
                        date_heading(first),
                        date_heading(last),
                        period_title(first, last)
                    )
                }
            }
        }
    }

    pub(super) const fn can_create(&self) -> bool {
        self.can_create
    }

    /// The flyout for a new event at the next whole hour, as the New event button opens it.
    pub(crate) fn begin_create(&mut self, app: &MailcalApp) {
        let draft = now_in(&self.zone).and_then(|(date, minutes)| {
            app.event_draft_new(EventDraftAt::Now {
                date: date.to_string(),
                minutes,
            })
        });
        self.open_popover(draft.map(CalendarDialog::QuickCreate));
    }

    /// The flyout for a new event on the slot drawn on the grid.
    pub(crate) fn begin_create_at(&mut self, app: &MailcalApp, slot: CreateSlot) {
        let at = EventDraftAt::Slot {
            date: slot.date.to_string(),
            start_minutes: slot.start_minutes,
            end_minutes: slot.end_minutes,
        };
        self.open_popover(app.event_draft_new(at).map(CalendarDialog::QuickCreate));
    }

    /// The flyout for a whole-day event on `date`, a day picked in the month.
    pub(crate) fn begin_create_on(&mut self, app: &MailcalApp, date: &str) {
        let at = EventDraftAt::Day {
            date: date.to_owned(),
        };
        self.open_popover(app.event_draft_new(at).map(CalendarDialog::QuickCreate));
    }

    /// The editor window over a draft the flyout hands on as it stands.
    pub(crate) fn expand_draft(&mut self, draft: EventDraft) {
        self.open_dialog(CalendarDialog::Editor(draft));
    }

    pub(crate) fn open_event(&mut self, app: &MailcalApp, event: EventIdentity) {
        // The token travels into the read, so the times are the occurrence's rather than the
        // series'; a series' own start is its *first* occurrence's. What comes back names what
        // the core actually resolved, which is what every question about scope is asked from.
        let Some(detail) = app.event_detail(event.account, event.key, Some(event.occurrence))
        else {
            self.open_popover(None);
            return;
        };
        let calendar_name = self.calendar_name(&detail.account, &detail.calendar);
        self.open_dialog(CalendarDialog::Peek(EventDetails::from_binding(
            detail,
            calendar_name,
        )));
    }

    /// The detail window over the event the peek shows.
    pub(crate) fn expand_detail(&mut self) {
        if let Some(CalendarDialog::Peek(detail)) = self.dialog.clone() {
            self.open_dialog(CalendarDialog::Detail(detail));
        }
    }

    /// The event the peek or the detail window shows.
    fn shown_event(&self) -> Option<&EventDetails> {
        match &self.dialog {
            Some(CalendarDialog::Peek(detail) | CalendarDialog::Detail(detail)) => Some(detail),
            _ => None,
        }
    }

    /// The editor window over the event shown, for the occurrences `scope` names.
    pub(crate) fn begin_edit(&mut self, app: &MailcalApp, scope: EventEditScope) {
        let Some(detail) = self.shown_event() else {
            return;
        };
        let draft = app.event_draft_edit(
            detail.account.clone(),
            detail.key.clone(),
            Some(detail.occurrence.clone()),
            scope,
        );
        if let Some(draft) = draft {
            self.open_dialog(CalendarDialog::Editor(draft));
        }
    }

    pub(crate) fn request_delete(&mut self, app: &MailcalApp, mut event: EventIdentity) {
        let Some(detail) = app.event_detail(
            event.account.clone(),
            event.key.clone(),
            Some(event.occurrence.clone()),
        ) else {
            return;
        };
        if detail.can_write {
            // The core's answer, not the caller's: a token that has gone stale names no
            // occurrence, and a delete offered over it would remove the wrong thing.
            event.occurrence.clone_from(&detail.occurrence_start);
            self.open_dialog(CalendarDialog::ConfirmDelete(DeleteRequest {
                identity: event,
                is_recurring: detail.is_recurring,
            }));
        }
    }

    pub(crate) fn request_delete_current(&mut self) {
        let Some(detail) = self.shown_event() else {
            return;
        };
        if detail.can_write {
            let request = DeleteRequest {
                identity: EventIdentity {
                    account: detail.account.clone(),
                    key: detail.key.clone(),
                    occurrence: detail.occurrence.clone(),
                },
                is_recurring: detail.is_recurring,
            };
            self.open_dialog(CalendarDialog::ConfirmDelete(request));
        }
    }

    pub(crate) fn dismiss_dialog(&mut self) {
        self.dialog = None;
    }

    /// Opens a popover, or forgets where it would have pointed when there is none to open.
    fn open_popover(&mut self, dialog: Option<CalendarDialog>) {
        match dialog {
            Some(dialog) => self.open_dialog(dialog),
            None => super::anchor::clear(),
        }
    }

    pub(super) fn open_dialog(&mut self, dialog: CalendarDialog) {
        self.dialog = Some(dialog);
        self.dialog_generation = self.dialog_generation.wrapping_add(1);
    }

    fn calendar_name(&self, account: &str, calendar: &str) -> String {
        self.page
            .calendars
            .iter()
            .chain(self.month.calendars.iter())
            .find(|row| row.account == account && row.id == calendar)
            .map_or_else(|| calendar.to_owned(), |row| row.name.clone())
    }
}

fn align_week(app: &MailcalApp, date: Date) -> Date {
    parse_date(&app.week_start_date(date.to_string())).unwrap_or(date)
}

#[path = "model_focus.rs"]
mod focus;

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;

fn range_columns(mode: CalendarMode, focus: Date, week_anchor: Date) -> u32 {
    let visible = mode.columns();
    if !matches!(mode, CalendarMode::Day | CalendarMode::ThreeDay) {
        return 7;
    }
    let focus_index = usize::try_from((focus - week_anchor).whole_days().clamp(0, 6)).unwrap_or(0);
    u32::try_from(7_usize.max(focus_index.saturating_add(visible))).unwrap_or(7)
}
