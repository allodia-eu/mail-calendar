//! The scheduling assistant inside the event editor's window (`docs/scheduling-assistant.md`,
//! rule 14): the people on the left, one timeline scrolling sideways across days, the chosen time
//! as a frame across every row, whether everyone is free, and times that suit.
//!
//! The editor stays the owner of what the event holds: the assistant edits its start, end and
//! invitee list in place, and sends the core what they are as they change. The core decides every
//! row, block and suggestion; this draws them and words what the catalog has words for.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::Arc,
};

use adw::prelude::*;
use footer::Footer;
use gtk::accessible::Property as AccessibleProperty;
use layout::{Shown, shift_for_first_day, update_span};
use mailcal_bindings::{
    Intent, MailcalApp, SchedulingGroup, SchedulingIntent, SchedulingNotOffered, SchedulingRooms,
    SchedulingSnapshot, SchedulingSuggestion,
};
use people::{Actions, People};
use time::Date;
use timeline::Timeline;

use super::{
    date::{parse_date, parse_wall},
    invitees_editor::{Invitees, Redraw},
    when::WhenRows,
};
use crate::l10n;

mod chrome;
pub(in crate::ui::calendar) mod entry;
mod footer;
mod layout;
mod paint;
mod people;
mod roster;
mod spoken;
mod timeline;

#[cfg(test)]
#[path = "scheduling_widget_tests.rs"]
pub(crate) mod widget_tests;

/// What the editor hands the assistant: the values it edits in place and how to reach the rest.
pub(super) struct Hand {
    pub(super) app: Option<Arc<MailcalApp>>,
    /// The form's own start and end rows, drawn again when the assistant is left.
    pub(super) form_rows: WhenRows,
    pub(super) form_all_day: gtk::Switch,
    pub(super) invitees: Invitees,
    pub(super) redraw_invitees: Redraw,
    pub(super) zone: String,
    pub(super) use_24_hour: bool,
    /// The calendar picked now, as the account and calendar keys the core knows it by.
    pub(super) calendar: Rc<dyn Fn() -> Option<(String, String)>>,
    pub(super) organiser: Rc<dyn Fn() -> String>,
    /// Addresses on the meeting that no control here edits.
    pub(super) others: Vec<String>,
    /// Goes back to the form.
    pub(super) back: Rc<dyn Fn()>,
    /// The start and end of the stored meeting being edited, so its own busy time is not a clash.
    pub(super) original: Option<(String, String)>,
    /// Where intents go instead of the core, for a test that reads them.
    pub(super) sink: Option<Rc<dyn Fn(SchedulingIntent)>>,
}

thread_local! {
    static OPEN: RefCell<Weak<Assistant>> = const { RefCell::new(Weak::new()) };
}

/// Reads what the core holds back out for the assistant that is open, if one is. Called when
/// `Surface::Scheduling` signals.
pub(in crate::ui) fn pull(app: &MailcalApp) {
    let Some(assistant) = OPEN.with(|open| open.borrow().upgrade()) else {
        return;
    };
    if let Some(snapshot) = app.scheduling_snapshot() {
        assistant.apply(snapshot);
    }
    assistant.apply_rooms(&app.scheduling_rooms());
}

pub(super) struct Assistant {
    hand: Hand,
    root: gtk::Box,
    pages: gtk::Stack,
    not_offered: gtk::Label,
    notice: gtk::Label,
    all_day: gtk::Switch,
    header_rows: WhenRows,
    people: People,
    timeline: Rc<Timeline>,
    footer: Rc<Footer>,
    state: RefCell<State>,
    syncing: Cell<bool>,
}

#[derive(Default)]
struct State {
    snapshot: Option<Rc<SchedulingSnapshot>>,
    /// The account and calendar a session was opened for.
    opened: Option<(String, String)>,
    /// What the timeline was last asked to show.
    requested: Option<Shown>,
    /// The chosen time moved: show it again once the strip is laid out.
    reveal: bool,
    /// The assistant was opened: show the working day once the strip is laid out.
    opening: bool,
}

impl Assistant {
    pub(super) fn new(hand: Hand) -> Rc<Self> {
        let all_day = gtk::Switch::new();
        all_day.set_valign(gtk::Align::Center);
        all_day.update_property(&[AccessibleProperty::Label(l10n::calendar_all_day())]);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let not_offered = gtk::Label::new(None);
        let notice = gtk::Label::new(None);
        let pages = gtk::Stack::new();

        let assistant = Rc::new_cyclic(|me: &Weak<Self>| {
            let after_change = {
                let me = me.clone();
                Rc::new(move || {
                    if let Some(assistant) = me.upgrade() {
                        assistant.edited(true);
                    }
                }) as Rc<dyn Fn()>
            };
            let header_rows = WhenRows::new(
                Rc::clone(&hand.form_rows.when),
                hand.use_24_hour,
                after_change,
            );
            let moved: timeline::Moved = {
                let me = me.clone();
                Rc::new(move |day, minutes| {
                    me.upgrade()
                        .is_some_and(|assistant| assistant.moved_to(day, minutes))
                })
            };
            let scrolled: Rc<dyn Fn()> = {
                let me = me.clone();
                Rc::new(move || {
                    if let Some(assistant) = me.upgrade() {
                        assistant.scrolled();
                    }
                })
            };
            let timeline = Timeline::new(&moved, scrolled, hand.use_24_hour);
            let footer = Footer::new({
                let me = me.clone();
                Rc::new(move |suggestion: &SchedulingSuggestion| {
                    if let Some(assistant) = me.upgrade() {
                        assistant.suggested(suggestion);
                    }
                })
            });
            let actions = Actions {
                add: {
                    let me = me.clone();
                    Rc::new(move |group, typed: &str, name| {
                        me.upgrade()
                            .map_or(Ok(()), |assistant| assistant.add(group, typed, name))
                    })
                },
                remove: {
                    let me = me.clone();
                    Rc::new(move |address: &str| {
                        if let Some(assistant) = me.upgrade() {
                            assistant.remove(address);
                        }
                    })
                },
                list_rooms: {
                    let me = me.clone();
                    Rc::new(move || {
                        if let Some(assistant) = me.upgrade() {
                            assistant.send(SchedulingIntent::ListRooms);
                        }
                    })
                },
            };
            let people = People::new(hand.app.as_ref(), &actions);
            Self {
                hand,
                root,
                pages,
                not_offered,
                notice,
                all_day,
                header_rows,
                people,
                timeline,
                footer,
                state: RefCell::new(State::default()),
                syncing: Cell::new(false),
            }
        });
        assistant.assemble();
        assistant
    }

    /// Adds what is typed in the assistant's own add fields; `false` when one is refused.
    pub(super) fn take_typed(&self) -> bool {
        self.people.take_typed()
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// The assistant comes on screen: the form's time and people are what it starts from.
    pub(super) fn enter(self: &Rc<Self>) {
        OPEN.with(|open| *open.borrow_mut() = Rc::downgrade(self));
        self.syncing.set(true);
        self.all_day
            .set_active(self.hand.form_rows.when.borrow().all_day());
        self.syncing.set(false);
        self.header_rows.redraw();
        self.notice.set_visible(false);
        let now = (self.hand.calendar)();
        let Some((account, calendar)) = now.clone() else {
            return;
        };
        if self.state.borrow().opened != now {
            self.send(SchedulingIntent::Open {
                account,
                calendar,
                zone: self.hand.zone.clone(),
                original_start: self.hand.original.as_ref().map(|span| span.0.clone()),
                original_end: self.hand.original.as_ref().map(|span| span.1.clone()),
            });
            let mut state = self.state.borrow_mut();
            state.opened = now;
            state.requested = None;
            state.snapshot = None;
        }
        self.state.borrow_mut().opening = true;
        self.edited(false);
    }

    /// The assistant goes off screen: the form draws what it changed.
    pub(super) fn leave(&self) {
        self.hand.form_rows.redraw();
        (self.hand.redraw_invitees)();
    }

    /// The editor closed: the core drops everything it held.
    pub(super) fn close(&self) {
        if self.state.borrow_mut().opened.take().is_some() {
            self.send(SchedulingIntent::Close);
        }
        OPEN.with(|open| {
            if open
                .borrow()
                .upgrade()
                .is_some_and(|open| std::ptr::eq(Rc::as_ptr(&open), self))
            {
                *open.borrow_mut() = Weak::new();
            }
        });
    }

    fn send(&self, intent: SchedulingIntent) {
        if let Some(sink) = &self.hand.sink {
            sink(intent);
        } else if let Some(app) = &self.hand.app {
            app.dispatch(Intent::Scheduling { intent });
        }
    }

    fn event_day(&self) -> Date {
        self.hand.form_rows.when.borrow().start_day()
    }

    /// What the form holds changed: tell the core, and bring the timeline to the new time.
    fn edited(&self, reveal: bool) {
        if self.state.borrow().opened.is_none() {
            return;
        }
        let (start, end, all_day) = {
            let when = self.hand.form_rows.when.borrow();
            (when.start_value(), when.end_value(), when.all_day())
        };
        let (start, end) = update_span(&start, &end, all_day);
        self.send(SchedulingIntent::Update {
            start,
            end,
            all_day,
            people: self.hand.invitees.borrow().clone(),
        });
        let day = self.event_day();
        let mut state = self.state.borrow_mut();
        state.reveal |= reveal;
        if !state.requested.is_some_and(|shown| shown.covers(day)) {
            let shown = Shown::around(day);
            state.requested = Some(shown);
            drop(state);
            self.show_days(shown);
        }
    }

    fn show_days(&self, shown: Shown) {
        self.send(SchedulingIntent::ShowDays {
            first: shown.first.to_string(),
            count: shown.count,
        });
    }

    /// The frame was put at a day column and a time; whether that changed the editor's time.
    fn moved_to(&self, day: i32, minutes: u32) -> bool {
        let Some(first) = self.first_day() else {
            return false;
        };
        let date = layout::date_of(first, day);
        let changed = {
            let mut when = self.hand.form_rows.when.borrow_mut();
            let before = when.clone();
            when.set_start_at(date, minutes);
            *when != before
        };
        if changed {
            self.header_rows.redraw();
            self.edited(false);
        }
        changed
    }

    fn suggested(&self, suggestion: &SchedulingSuggestion) {
        let (Some(start), Some(end)) = (parse_wall(&suggestion.start), parse_wall(&suggestion.end))
        else {
            return;
        };
        self.hand.form_rows.when.borrow_mut().set_span(start, end);
        self.header_rows.redraw();
        self.edited(true);
    }

    fn first_day(&self) -> Option<Date> {
        let state = self.state.borrow();
        let snapshot = state.snapshot.as_ref()?;
        parse_date(&snapshot.days.first()?.date)
    }

    /// The strip scrolled: more days are asked for as its edge comes near.
    fn scrolled(&self) {
        if !self.timeline.is_laid_out() {
            return;
        }
        let (first, last) = self.timeline.visible_days();
        let mut state = self.state.borrow_mut();
        let Some(snapshot) = state.snapshot.clone() else {
            return;
        };
        let Some(first_day) = snapshot.days.first().and_then(|day| parse_date(&day.date)) else {
            return;
        };
        let shown = Shown {
            first: first_day,
            count: u32::try_from(snapshot.days.len()).unwrap_or(1),
        };
        let Some(wider) = shown.extended(first, last) else {
            return;
        };
        if state.requested == Some(wider) {
            return;
        }
        state.requested = Some(wider);
        drop(state);
        self.show_days(wider);
    }

    fn add(
        &self,
        group: SchedulingGroup,
        typed: &str,
        name: Option<String>,
    ) -> Result<(), &'static str> {
        let organiser = (self.hand.organiser)();
        let added = roster::admit(
            &mut self.hand.invitees.borrow_mut(),
            typed,
            name,
            group,
            &organiser,
            &self.hand.others,
        );
        match added {
            Ok(()) => {
                self.notice.set_visible(false);
                self.edited(false);
                self.render();
                Ok(())
            }
            Err(said) => {
                self.notice.set_text(said);
                self.notice.set_visible(true);
                Err(said)
            }
        }
    }

    fn remove(&self, address: &str) {
        roster::drop_address(&mut self.hand.invitees.borrow_mut(), address);
        self.edited(false);
        self.render();
    }

    /// The core answered: draws it, keeping the same moment under the same pixel when the days
    /// shown moved.
    fn apply(&self, snapshot: SchedulingSnapshot) {
        let snapshot = Rc::new(snapshot);
        let (before, reveal, opening) = {
            let mut state = self.state.borrow_mut();
            let before = state
                .snapshot
                .as_ref()
                .and_then(|old| old.days.first())
                .and_then(|day| parse_date(&day.date));
            state.snapshot = Some(Rc::clone(&snapshot));
            (
                before,
                std::mem::take(&mut state.reveal),
                std::mem::take(&mut state.opening),
            )
        };
        self.render();
        let after = snapshot.days.first().and_then(|day| parse_date(&day.date));
        if let (Some(before), Some(after)) = (before, after)
            && before != after
        {
            self.timeline.set_offset(
                self.timeline.offset()
                    + shift_for_first_day(before, after, layout::PIXELS_PER_HOUR),
            );
        }
        if opening {
            self.timeline
                .open_at(snapshot.chosen, snapshot.opens_at_minutes);
        } else if reveal {
            self.timeline.reveal_chosen(snapshot.chosen);
        }
    }

    fn apply_rooms(&self, rooms: &SchedulingRooms) {
        self.people.show_rooms(rooms);
    }

    /// Draws the last snapshot with the people still invited.
    fn render(&self) {
        let Some(snapshot) = self.state.borrow().snapshot.clone() else {
            return;
        };
        match snapshot.not_offered {
            Some(SchedulingNotOffered::ServerCannot) => {
                self.not_offered
                    .set_text(l10n::scheduling_not_offered_server());
                self.pages.set_visible_child_name("not-offered");
                return;
            }
            Some(SchedulingNotOffered::AccountCannot) => {
                self.not_offered
                    .set_text(l10n::scheduling_not_offered_account());
                self.pages.set_visible_child_name("not-offered");
                return;
            }
            None => self.pages.set_visible_child_name("view"),
        }
        let listed: Vec<usize> = {
            let invitees = self.hand.invitees.borrow();
            (0..snapshot.rows.len())
                .filter(|index| roster::is_listed(&snapshot.rows[*index], &invitees))
                .collect()
        };
        let rows: Vec<_> = listed.iter().map(|index| &snapshot.rows[*index]).collect();
        let metrics = self.people.show(&rows);
        let all_day = self.hand.form_rows.when.borrow().all_day();
        self.timeline
            .show(Rc::clone(&snapshot), listed, all_day, metrics);
        self.footer.show(&snapshot, self.hand.use_24_hour);
    }
}
