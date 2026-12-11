//! An event's start and end in the editor, over the core's draft (`mailcal_bindings::EventDraft`):
//! a day button and a time list for each end, as Outlook sets them. Every change goes through the
//! core, which keeps the event's length when the start moves; the end's list counts from the start
//! and says how long each choice lasts.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use mailcal_bindings::{
    EventDraft, EventDraftChange, EventDraftView, event_draft_change, event_draft_view,
};
use time::{Date, PrimitiveDateTime};

use super::{
    date::{medium_date, parse_date},
    time_list::{TimeEntry, time_field},
};
use crate::{l10n, ui::controls::form::day_button};

/// The draft the editor holds, shared by every control that edits it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct When {
    draft: EventDraft,
}

impl When {
    pub(super) const fn new(draft: EventDraft) -> Self {
        Self { draft }
    }

    pub(super) const fn draft(&self) -> &EventDraft {
        &self.draft
    }

    pub(super) fn view(&self) -> EventDraftView {
        event_draft_view(self.draft.clone())
    }

    /// Makes `change` through the core.
    pub(super) fn apply(&mut self, change: EventDraftChange) {
        self.draft = event_draft_change(self.draft.clone(), change);
    }

    pub(super) const fn all_day(&self) -> bool {
        self.draft.values.all_day
    }

    pub(super) fn set_all_day(&mut self, all_day: bool) {
        self.apply(EventDraftChange::AllDay { all_day });
    }

    pub(super) fn start_day(&self) -> Date {
        parse_date(&self.draft.values.start_date).unwrap_or(Date::MIN)
    }

    pub(super) fn end_day(&self) -> Date {
        parse_date(&self.draft.values.end_date).unwrap_or(Date::MIN)
    }

    pub(super) const fn start_minutes(&self) -> u32 {
        self.draft.values.start_minutes
    }

    pub(super) const fn end_minutes(&self) -> u32 {
        self.draft.values.end_minutes
    }

    /// The start as the assistant reads it: a wall clock, or the day of an all-day event.
    pub(super) fn start_value(&self) -> String {
        self.value(self.start_day(), self.start_minutes())
    }

    /// The end as the assistant reads it; an all-day event's is its last day.
    pub(super) fn end_value(&self) -> String {
        self.value(self.end_day(), self.end_minutes())
    }

    fn value(&self, day: Date, minutes: u32) -> String {
        if self.all_day() {
            day.to_string()
        } else {
            format!("{day}T{:02}:{:02}:00", minutes / 60, minutes % 60)
        }
    }

    /// Moves the start to `minutes` past midnight on `day`, and the end with it.
    pub(super) fn set_start_at(&mut self, day: Date, minutes: u32) {
        self.apply(EventDraftChange::StartDate {
            date: day.to_string(),
        });
        self.apply(EventDraftChange::StartTime { minutes });
    }

    /// Sets both ends, as a suggested time does.
    pub(super) fn set_span(&mut self, start: PrimitiveDateTime, end: PrimitiveDateTime) {
        self.set_start_at(start.date(), minutes(start));
        self.apply(EventDraftChange::EndDate {
            date: end.date().to_string(),
        });
        self.apply(EventDraftChange::EndTime {
            minutes: minutes(end),
        });
    }

    /// A draft over `start` and `end` as the form's strings give them, for a test.
    #[cfg(test)]
    pub(super) fn parse(start: &str, end: &str, all_day: bool) -> Option<Self> {
        let split = |value: &str| -> Option<(String, u32)> {
            let (day, clock) = value.split_once('T').unwrap_or((value, "09:00:00"));
            parse_date(day)?;
            let mut parts = clock.split(':');
            let hours: u32 = parts.next()?.parse().ok()?;
            let minutes: u32 = parts.next()?.parse().ok()?;
            Some((day.to_owned(), hours * 60 + minutes))
        };
        let (start_date, start_minutes) = split(start)?;
        let (end_date, end_minutes) = split(end)?;
        let mut draft = placeholder();
        draft.values.all_day = all_day;
        draft.values.start_date = start_date;
        draft.values.start_minutes = start_minutes;
        draft.values.end_date = end_date;
        draft.values.end_minutes = if all_day {
            start_minutes + 60
        } else {
            end_minutes
        };
        draft.opened = draft.values.clone();
        Some(Self { draft })
    }
}

fn minutes(at: PrimitiveDateTime) -> u32 {
    u32::from(at.hour()) * 60 + u32::from(at.minute())
}

/// An empty draft on no calendar, for a test that needs only its times.
#[cfg(test)]
fn placeholder() -> EventDraft {
    use mailcal_bindings::{DraftMeetingPick, EventDraftScope, EventDraftValues};
    let values = EventDraftValues {
        calendar: 0,
        title: String::new(),
        all_day: false,
        start_date: String::new(),
        start_minutes: 0,
        end_date: String::new(),
        end_minutes: 0,
        location: String::new(),
        notes: String::new(),
        repeat: None,
        invitees: Vec::new(),
        meeting: DraftMeetingPick::None,
        meeting_chosen: false,
    };
    EventDraft {
        scope: EventDraftScope::New,
        origin: None,
        calendars: Vec::new(),
        named: false,
        zone: String::new(),
        opened: values.clone(),
        values,
    }
}

/// The start's controls and the end's, drawn from one shared [`When`].
#[derive(Clone)]
pub(super) struct WhenRows {
    pub(super) when: Rc<RefCell<When>>,
    start: gtk::Box,
    end: gtk::Box,
    use_24_hour: bool,
    /// Whether the end's day is drawn when the event ends on the day it starts.
    always_end_day: bool,
    /// Told after the person changes either end.
    changed: Rc<dyn Fn()>,
}

fn buttons_box() -> gtk::Box {
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_valign(gtk::Align::Center);
    buttons
}

impl WhenRows {
    /// Controls over a [`When`] another set may also hold, drawn into boxes of their own.
    pub(super) fn new(when: Rc<RefCell<When>>, use_24_hour: bool, changed: Rc<dyn Fn()>) -> Self {
        Self::with_end_day(when, use_24_hour, true, changed)
    }

    /// As [`WhenRows::new`]; `always_end_day` false leaves the end's day out while the event ends
    /// on the day it starts, as the compact flyout does.
    pub(super) fn with_end_day(
        when: Rc<RefCell<When>>,
        use_24_hour: bool,
        always_end_day: bool,
        changed: Rc<dyn Fn()>,
    ) -> Self {
        let rows = Self {
            when,
            start: buttons_box(),
            end: buttons_box(),
            use_24_hour,
            always_end_day,
            changed,
        };
        rows.redraw();
        rows
    }

    /// The start's controls and the end's.
    pub(super) fn boxes(&self) -> (&gtk::Box, &gtk::Box) {
        (&self.start, &self.end)
    }

    /// Draws both ends again from the shared value, after something else changed it.
    pub(super) fn redraw(&self) {
        self.draw_start();
        self.draw_end();
    }

    /// Turns all-day on or off, which takes the time lists away or brings them back.
    pub(super) fn set_all_day(&self, all_day: bool) {
        self.when.borrow_mut().set_all_day(all_day);
        self.redraw();
    }

    fn told(&self, change: EventDraftChange) {
        self.when.borrow_mut().apply(change);
        self.redraw();
        (self.changed)();
    }

    fn draw_start(&self) {
        clear(&self.start);
        let (day, view) = {
            let when = self.when.borrow();
            (when.start_day(), when.view())
        };
        let rows = self.clone();
        self.start
            .append(&Self::day(day, l10n::event_start_date(), move |date| {
                rows.told(EventDraftChange::StartDate { date });
            }));
        if view.all_day {
            return;
        }
        let entries: Vec<TimeEntry> = view
            .start_choices
            .iter()
            .map(|choice| TimeEntry::new(choice, self.use_24_hour))
            .collect();
        let current = view
            .start_choices
            .iter()
            .position(|choice| choice.minutes == view.start_minutes);
        let (rows, typing) = (self.clone(), self.clone());
        let field = time_field(
            "event-start-time",
            l10n::event_start_time(),
            &super::date::clock(view.start_minutes, self.use_24_hour),
            (&entries, current),
            move |index| {
                let minutes = rows
                    .when
                    .borrow()
                    .view()
                    .start_choices
                    .get(index)
                    .map(|c| c.minutes);
                if let Some(minutes) = minutes {
                    rows.told(EventDraftChange::StartTime { minutes });
                }
            },
            move |minutes| typing.told(EventDraftChange::StartTime { minutes }),
        );
        self.start.append(&field);
    }

    fn draw_end(&self) {
        clear(&self.end);
        let (day, view) = {
            let when = self.when.borrow();
            (when.end_day(), when.view())
        };
        if self.always_end_day || view.spans_days || view.all_day {
            let rows = self.clone();
            self.end
                .append(&Self::day(day, l10n::event_end_date(), move |date| {
                    rows.told(EventDraftChange::EndDate { date });
                }));
        }
        if view.all_day {
            return;
        }
        let entries: Vec<TimeEntry> = view
            .end_choices
            .iter()
            .map(|choice| TimeEntry::new(choice, self.use_24_hour))
            .collect();
        let (rows, typing) = (self.clone(), self.clone());
        let field = time_field(
            "event-end-time",
            l10n::event_end_time(),
            &super::date::clock(view.end_minutes, self.use_24_hour),
            (&entries, view.end_choice.map(|i| i as usize)),
            move |index| {
                let after = rows
                    .when
                    .borrow()
                    .view()
                    .end_choices
                    .get(index)
                    .and_then(|choice| choice.duration_minutes);
                if let Some(minutes) = after {
                    rows.told(EventDraftChange::EndAfter { minutes });
                }
            },
            move |minutes| typing.told(EventDraftChange::EndTime { minutes }),
        );
        self.end.append(&field);
    }

    fn day(day: Date, name: &str, picked: impl Fn(String) + 'static) -> gtk::MenuButton {
        let iso = day.to_string();
        let label = medium_date(day);
        let button = day_button(name, Some(&iso), &label, None, move |value| {
            if let Some(value) = value.filter(|value| parse_date(value).is_some()) {
                picked(value);
            }
        });
        button.set_widget_name(if name == l10n::event_start_date() {
            "event-start-date"
        } else {
            "event-end-date"
        });
        button
    }
}

fn clear(target: &gtk::Box) {
    while let Some(child) = target.first_child() {
        target.remove(&child);
    }
}

#[cfg(test)]
#[path = "when_tests.rs"]
mod tests;
