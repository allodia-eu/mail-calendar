//! The scheduling assistant inside the event editor's window (`docs/scheduling-assistant.md`,
//! rule 14): the people on the left, one timeline scrolling sideways across days, the chosen time as
//! a frame across every row, whether everyone is free, and times that suit.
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
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::{
    Intent, MailcalApp, SchedulingGroup, SchedulingIntent, SchedulingNotOffered,
    SchedulingRooms, SchedulingSnapshot, SchedulingSuggestion,
};
use time::Date;

use super::{
    date::{parse_date, parse_wall},
    editor::EventEditor,
    invitees_editor::{Invitees, Redraw},
    when::WhenRows,
};
use crate::{l10n, ui::icons};
use {
    footer::Footer,
    layout::{Shown, shift_for_first_day, update_span},
    people::{Actions, People},
    timeline::Timeline,
};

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
    pub(super) form_all_day: adw::SwitchRow,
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
}

/// What the form's calendar picker and invitees say about offering the assistant.
pub(super) fn offered(editor: &EventEditor, calendar: u32) -> bool {
    editor.can_check_availability(calendar)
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
            let header_rows =
                WhenRows::new(Rc::clone(&hand.form_rows.when), hand.use_24_hour, after_change);
            let moved: timeline::Moved = {
                let me = me.clone();
                Rc::new(move |day, minutes| {
                    if let Some(assistant) = me.upgrade() {
                        assistant.moved_to(day, minutes);
                    }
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
            let timeline = Timeline::new(moved, scrolled, hand.use_24_hour);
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
                            .is_some_and(|assistant| assistant.add(group, typed, name))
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
            let people = People::new(hand.app.clone(), &actions);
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

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    fn assemble(self: &Rc<Self>) {
        self.root.append(&self.top_bar());
        self.root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        self.notice.add_css_class("error");
        self.notice.set_xalign(0.0);
        self.notice.set_wrap(true);
        self.notice.set_margin_start(12);
        self.notice.set_visible(false);
        self.root.append(&self.notice);

        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.append(self.people.widget());
        body.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        body.append(self.timeline.widget());
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_child(Some(&body));
        scroll.set_vexpand(true);
        self.pages.add_named(&scroll, Some("view"));
        self.not_offered.set_wrap(true);
        self.not_offered.add_css_class("dim-label");
        self.not_offered.set_vexpand(true);
        self.not_offered.set_valign(gtk::Align::Center);
        self.pages.add_named(&self.not_offered, Some("not-offered"));
        self.root.append(&self.pages);
        self.root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        self.root.append(self.footer.widget());
    }

    fn top_bar(self: &Rc<Self>) -> gtk::Box {
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        bar.set_margin_start(12);
        bar.set_margin_end(12);
        bar.set_margin_top(8);
        bar.set_margin_bottom(8);
        let back = gtk::Button::new();
        let content = adw::ButtonContent::new();
        content.set_icon_name(icons::PREVIOUS);
        content.set_label(l10n::action_done());
        back.set_child(Some(&content));
        back.update_property(&[AccessibleProperty::Label(l10n::action_done())]);
        let leave = Rc::clone(&self.hand.back);
        back.connect_clicked(move |_| leave());
        bar.append(&back);

        let (start, end) = self.header_rows.boxes();
        for (label, buttons) in [(l10n::event_start(), start), (l10n::event_end(), end)] {
            let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let name = gtk::Label::new(Some(label));
            name.add_css_class("dim-label");
            field.append(&name);
            field.append(buttons);
            bar.append(&field);
        }
        let all_day = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let name = gtk::Label::new(Some(l10n::calendar_all_day()));
        all_day.append(&name);
        all_day.append(&self.all_day);
        bar.append(&all_day);
        let weak = Rc::downgrade(self);
        self.all_day.connect_active_notify(move |switch| {
            let Some(assistant) = weak.upgrade() else {
                return;
            };
            if assistant.syncing.get() {
                return;
            }
            assistant.header_rows.set_all_day(switch.is_active());
            assistant.hand.form_all_day.set_active(switch.is_active());
            assistant.edited(true);
        });

        let zone = gtk::Label::new(Some(&self.hand.zone));
        zone.add_css_class("dim-label");
        zone.set_hexpand(true);
        zone.set_halign(gtk::Align::End);
        zone.set_tooltip_text(Some(l10n::tz_picker_label()));
        bar.append(&zone);
        bar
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
            });
            let mut state = self.state.borrow_mut();
            state.opened = now;
            state.requested = None;
            state.snapshot = None;
        }
        self.state.borrow_mut().reveal = true;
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
        if let Some(app) = &self.hand.app {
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

    /// The frame was put at a day column and a time.
    fn moved_to(&self, day: i32, minutes: u32) {
        let Some(first) = self.first_day() else {
            return;
        };
        let date = layout::date_of(first, day);
        {
            let mut when = self.hand.form_rows.when.borrow_mut();
            when.set_start_at(date, minutes);
        }
        self.header_rows.redraw();
        self.edited(false);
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

    fn add(&self, group: SchedulingGroup, typed: &str, name: Option<String>) -> bool {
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
                true
            }
            Err(said) => {
                self.notice.set_text(said);
                self.notice.set_visible(true);
                false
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
        let (before, reveal) = {
            let mut state = self.state.borrow_mut();
            let before = state
                .snapshot
                .as_ref()
                .and_then(|old| old.days.first())
                .and_then(|day| parse_date(&day.date));
            state.snapshot = Some(Rc::clone(&snapshot));
            (before, std::mem::take(&mut state.reveal))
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
        if reveal {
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
                self.not_offered.set_text(l10n::scheduling_not_offered_server());
                self.pages.set_visible_child_name("not-offered");
                return;
            }
            Some(SchedulingNotOffered::AccountCannot) => {
                self.not_offered.set_text(l10n::scheduling_not_offered_account());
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
        self.people.show(&rows);
        let all_day = self.hand.form_rows.when.borrow().all_day();
        self.timeline.show(Rc::clone(&snapshot), listed, all_day);
        self.footer.show(&snapshot, self.hand.use_24_hour);
    }
}
