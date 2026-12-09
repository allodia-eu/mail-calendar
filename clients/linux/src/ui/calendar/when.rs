//! An event's start and end in the editor: a day button and a time button for each, as GNOME
//! Calendar sets them, over the wall-clock strings the editor's form carries
//! (`YYYY-MM-DDTHH:MM:SS`, or `YYYY-MM-DD` for an all-day event, whose end is the last day).
//!
//! Moving the start keeps the event's length, so the end follows it rather than the form turning
//! invalid under the person's hands.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use time::{Date, Duration, PrimitiveDateTime, Time};

use super::date::{date_from_wall, parse_date, parse_wall, wall_string};
use crate::{
    l10n,
    ui::controls::{form::day_button, time::time_button},
};

/// The start and end the editor holds. All-day keeps the times it had, so turning it off again
/// brings them back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct When {
    start: PrimitiveDateTime,
    end: PrimitiveDateTime,
    all_day: bool,
}

impl When {
    /// Read from the form's strings; an all-day value carries no time, and gets 09:00 to 10:00.
    pub(super) fn parse(start: &str, end: &str, all_day: bool) -> Option<Self> {
        let at = |value: &str, hour: u8| {
            parse_wall(value).or_else(|| {
                Some(PrimitiveDateTime::new(
                    date_from_wall(value)?,
                    Time::from_hms(hour, 0, 0).ok()?,
                ))
            })
        };
        let start = at(start, 9)?;
        let mut end = at(end, 10)?;
        if end <= start {
            end = start + Duration::hours(1);
        }
        Some(Self {
            start,
            end,
            all_day,
        })
    }

    pub(super) fn start_value(&self) -> String {
        self.value(self.start)
    }

    pub(super) fn end_value(&self) -> String {
        self.value(self.end)
    }

    fn value(&self, at: PrimitiveDateTime) -> String {
        if self.all_day {
            at.date().to_string()
        } else {
            wall_string(at)
        }
    }

    pub(super) const fn all_day(&self) -> bool {
        self.all_day
    }

    pub(super) const fn set_all_day(&mut self, all_day: bool) {
        self.all_day = all_day;
    }

    pub(super) fn start_day(&self) -> Date {
        self.start.date()
    }

    pub(super) fn end_day(&self) -> Date {
        self.end.date()
    }

    pub(super) fn start_minutes(&self) -> u32 {
        minutes(self.start)
    }

    pub(super) fn end_minutes(&self) -> u32 {
        minutes(self.end)
    }

    /// Moves the start to `day`, and the end with it.
    pub(super) fn set_start_day(&mut self, day: Date) {
        self.move_start(PrimitiveDateTime::new(day, self.start.time()));
    }

    /// Moves the start to `minutes` past midnight, and the end with it.
    pub(super) fn set_start_minutes(&mut self, minutes: u32) {
        self.move_start(PrimitiveDateTime::new(self.start.date(), clock(minutes)));
    }

    /// Moves the start to `minutes` past midnight on `day`, and the end with it.
    pub(super) fn set_start_at(&mut self, day: Date, minutes: u32) {
        self.move_start(PrimitiveDateTime::new(day, clock(minutes)));
    }

    /// Sets both ends, as a suggested time does.
    pub(super) const fn set_span(&mut self, start: PrimitiveDateTime, end: PrimitiveDateTime) {
        self.start = start;
        self.end = end;
    }

    /// Moves the end to `day`; an end before the start is left for Save to refuse.
    pub(super) fn set_end_day(&mut self, day: Date) {
        self.end = PrimitiveDateTime::new(day, self.end.time());
    }

    pub(super) fn set_end_minutes(&mut self, minutes: u32) {
        self.end = PrimitiveDateTime::new(self.end.date(), clock(minutes));
    }

    fn move_start(&mut self, start: PrimitiveDateTime) {
        let length = self.end - self.start;
        self.start = start;
        self.end = start + length;
    }
}

fn minutes(at: PrimitiveDateTime) -> u32 {
    u32::from(at.hour()) * 60 + u32::from(at.minute())
}

fn clock(minutes: u32) -> Time {
    let (hour, minute) = (minutes / 60 % 24, minutes % 60);
    Time::from_hms(
        u8::try_from(hour).unwrap_or(0),
        u8::try_from(minute).unwrap_or(0),
        0,
    )
    .unwrap_or(Time::MIDNIGHT)
}

/// `HH:MM` as minutes past midnight.
fn minutes_of(time: &str) -> Option<u32> {
    let (hours, minutes) = time.split_once(':')?;
    let (hours, minutes) = (hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

fn hhmm(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Which end of the event a row sets.
#[derive(Clone, Copy)]
enum Edge {
    Start,
    End,
}

/// The two rows, drawn from one shared [`When`].
#[derive(Clone)]
pub(super) struct WhenRows {
    pub(super) when: Rc<RefCell<When>>,
    start: gtk::Box,
    end: gtk::Box,
    use_24_hour: bool,
    /// Told after the person changes either end.
    changed: Rc<dyn Fn()>,
}

/// Adds the start and end rows to `group`, holding `when`.
pub(super) fn append_when_rows(
    group: &adw::PreferencesGroup,
    when: When,
    use_24_hour: bool,
) -> WhenRows {
    let start_row = adw::ActionRow::builder().title(l10n::event_start()).build();
    let end_row = adw::ActionRow::builder().title(l10n::event_end()).build();
    start_row.set_widget_name("event-start");
    end_row.set_widget_name("event-end");
    let rows = WhenRows::new(Rc::new(RefCell::new(when)), use_24_hour, Rc::new(|| {}));
    start_row.add_suffix(&rows.start);
    end_row.add_suffix(&rows.end);
    group.add(&start_row);
    group.add(&end_row);
    rows
}

fn buttons_box() -> gtk::Box {
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_valign(gtk::Align::Center);
    buttons
}

impl WhenRows {
    /// Rows over a [`When`] another set of rows may also hold, drawn into boxes of their own.
    pub(super) fn new(
        when: Rc<RefCell<When>>,
        use_24_hour: bool,
        changed: Rc<dyn Fn()>,
    ) -> Self {
        let rows = Self {
            when,
            start: buttons_box(),
            end: buttons_box(),
            use_24_hour,
            changed,
        };
        rows.redraw();
        rows
    }

    /// The start's buttons and the end's.
    pub(super) fn boxes(&self) -> (&gtk::Box, &gtk::Box) {
        (&self.start, &self.end)
    }

    /// Draws both ends again from the shared value, after something else changed it.
    pub(super) fn redraw(&self) {
        self.draw(Edge::Start);
        self.draw(Edge::End);
    }

    /// Turns all-day on or off, which takes the time buttons away or brings them back.
    pub(super) fn set_all_day(&self, all_day: bool) {
        self.when.borrow_mut().set_all_day(all_day);
        self.draw(Edge::Start);
        self.draw(Edge::End);
    }

    /// Draws `edge`'s buttons again from the shared value.
    fn draw(&self, edge: Edge) {
        let target = match edge {
            Edge::Start => &self.start,
            Edge::End => &self.end,
        };
        while let Some(child) = target.first_child() {
            target.remove(&child);
        }
        let when = self.when.borrow().clone();
        let (day, minutes, day_name, time_name) = match edge {
            Edge::Start => (
                when.start_day(),
                when.start_minutes(),
                l10n::event_start_date(),
                l10n::event_start_time(),
            ),
            Edge::End => (
                when.end_day(),
                when.end_minutes(),
                l10n::event_end_date(),
                l10n::event_end_time(),
            ),
        };
        let iso = day.to_string();
        let label = super::date::medium_date(day);
        let rows = self.clone();
        let day_button = day_button(day_name, Some(&iso), &label, None, move |picked| {
            let Some(day) = picked.as_deref().and_then(parse_date) else {
                return;
            };
            match edge {
                Edge::Start => rows.when.borrow_mut().set_start_day(day),
                Edge::End => rows.when.borrow_mut().set_end_day(day),
            }
            // The day's popover has closed; the end may have moved with the start.
            rows.draw(edge);
            if matches!(edge, Edge::Start) {
                rows.draw(Edge::End);
            }
            (rows.changed)();
        });
        target.append(&day_button);
        if when.all_day() {
            return;
        }
        let rows = self.clone();
        let time = time_button(time_name, &hhmm(minutes), self.use_24_hour, move |told| {
            let Some(minutes) = minutes_of(&told) else {
                return;
            };
            match edge {
                // Only the other row is drawn again: this one's popover is still open, and the
                // button already says the time it set.
                Edge::Start => {
                    rows.when.borrow_mut().set_start_minutes(minutes);
                    rows.draw(Edge::End);
                }
                Edge::End => rows.when.borrow_mut().set_end_minutes(minutes),
            }
            (rows.changed)();
        });
        target.append(&time);
    }
}

#[cfg(test)]
#[path = "when_tests.rs"]
mod tests;
