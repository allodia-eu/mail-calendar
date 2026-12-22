//! Settings → Labels, drawn from the core's `labels_page` (`docs/labels.md`, rules 13 to 20).
//! Every control is drawn through [`controls`] and sends a `LabelsIntent`; the page keeps no copy
//! of a label and no rule of its own.
//!
//! The window asks the page to follow each `Surface::Labels` and `Surface::Settings` signal. Its
//! three parts (the account picker, what the last change came to, the list) are each drawn again
//! only when what they read moved, so an account answering never takes a row's control from under
//! a press, and a redraw waits while a list is open. The focus is put back on the control that
//! held it, found by its name.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::{Intent, LabelsIntent, LabelsPage, MailcalApp};

use super::{
    PageContext, SettingsWindow, calendar_follow::Followers, page_box, per_account, redraw,
};
use crate::{
    l10n,
    ui::{controls, label_words},
};

#[path = "labels_dialogs.rs"]
pub(in crate::ui) mod dialogs;
#[path = "labels_page.rs"]
mod page;

/// What the window keeps of Settings → Labels across its redraws: the page that follows the
/// core, and whether the page has told the core it is open, so a redraw of the window does not
/// ask the accounts again.
#[derive(Clone, Default)]
pub(super) struct Shown {
    followers: Followers,
    opened: Rc<Cell<bool>>,
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Shown")
    }
}

impl Shown {
    /// Forgets the page drawn before: the window is about to build it again.
    pub(super) fn clear(&self) {
        self.followers.clear();
    }
}

impl SettingsWindow {
    /// Brings Settings → Labels to the core's record, once for each read the model counted.
    pub(in crate::ui) fn follow_labels(&self, read: u64) {
        self.labels.followers.follow(read);
    }
}

pub(super) fn labels(ctx: &PageContext) -> gtk::Box {
    let content = page_box(l10n::settings_category_labels());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let parts = [(); 3].map(|()| gtk::Box::new(gtk::Orientation::Vertical, 18));
    for part in &parts {
        body.append(part);
    }
    content.append(&body);
    let [picker, outcome, list] = parts;
    let page = ctx.app.labels_page();
    let view = Rc::new(View {
        ctx: ctx.clone(),
        body,
        picker,
        outcome,
        list,
        drawn: RefCell::new(None),
        waiting_on: RefCell::new(None),
        said: Cell::new(page.outcome.map_or(0, |outcome| outcome.serial)),
        quiet: controls::QuietHold::new("labels"),
        handlers: RefCell::new(Vec::new()),
    });
    view.draw(page);
    let weak = Rc::downgrade(&view);
    let closing = ctx.window.connect_close_request(move |_| {
        if let Some(view) = weak.upgrade() {
            view.leave();
        }
        glib::Propagation::Proceed
    });
    view.handlers
        .borrow_mut()
        .push((ctx.window.clone().upcast(), closing));
    // Once the window holds its pages: the category stack is what says Labels is shown.
    let weak = Rc::downgrade(&view);
    glib::idle_add_local_once(move || {
        if let Some(view) = weak.upgrade() {
            view.watch_category();
        }
    });
    let following = Rc::clone(&view);
    ctx.labels.followers.add(move || following.follow());
    content
}

struct View {
    ctx: PageContext,
    body: gtk::Box,
    picker: gtk::Box,
    outcome: gtk::Box,
    list: gtk::Box,
    /// The page each part was drawn from.
    drawn: RefCell<Option<LabelsPage>>,
    waiting_on: RefCell<Option<glib::WeakRef<gtk::Popover>>>,
    /// The newest outcome said to assistive technology.
    said: Cell<u64>,
    /// How the controls work holds look while it is quick.
    quiet: controls::QuietHold,
    handlers: RefCell<Vec<(gtk::Widget, glib::SignalHandlerId)>>,
}

impl Drop for View {
    fn drop(&mut self) {
        for (widget, handler) in self.handlers.take() {
            widget.disconnect(handler);
        }
    }
}

impl View {
    fn send(&self) -> Rc<dyn Fn(LabelsIntent)> {
        let app = self.ctx.app.clone();
        Rc::new(move |intent| app.dispatch(Intent::Labels { intent }))
    }

    /// Follows which category the window shows: opening Labels asks the accounts again, once for
    /// each time it is opened (`docs/labels.md`, rule 19).
    fn watch_category(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let watched = per_account::watch_category(self.body.upcast_ref(), "labels", move |shown| {
            if let Some(view) = weak.upgrade() {
                view.category_shown(shown);
            }
        });
        self.handlers.borrow_mut().extend(watched);
    }

    fn category_shown(self: &Rc<Self>, shown: bool) {
        if !shown {
            if self.ctx.labels.opened.replace(false) {
                self.ctx.app.labels_page_closed();
            }
            return;
        }
        if !self.ctx.labels.opened.replace(true) {
            self.ctx.app.labels_page_opened();
        }
        self.follow();
    }

    fn follow(self: &Rc<Self>) {
        if !self.ctx.window.is_visible() {
            return;
        }
        let page = self.ctx.app.labels_page();
        if let Some(outcome) = page
            .outcome
            .filter(|outcome| outcome.serial > self.said.get())
        {
            self.said.set(outcome.serial);
            per_account::say_outcome(
                self.body.upcast_ref(),
                &label_words::outcome(&outcome),
                outcome.transient,
            );
        }
        if self.drawn.borrow().as_ref() == Some(&page) {
            return;
        }
        match redraw::open_popover(self.body.upcast_ref()) {
            Some(open) => self.wait_for(&open),
            None => self.draw(page),
        }
    }

    /// The window is closing: Labels counts as opened afresh next time.
    fn leave(&self) {
        if self.ctx.labels.opened.replace(false) {
            self.ctx.app.labels_page_closed();
        }
    }

    /// Follows again once `open` closes: on the next turn of the loop, since the row that owns the
    /// list is still handling the pick when it closes.
    fn wait_for(self: &Rc<Self>, open: &gtk::Popover) {
        let mut waiting = self.waiting_on.borrow_mut();
        if waiting.as_ref().and_then(glib::WeakRef::upgrade).as_ref() == Some(open) {
            return;
        }
        let view = Rc::downgrade(self);
        open.connect_closed(move |_| {
            let view = view.clone();
            glib::idle_add_local_once(move || {
                if let Some(view) = view.upgrade() {
                    view.follow();
                }
            });
        });
        *waiting = Some(open.downgrade());
    }

    /// Draws again each part whose record moved.
    fn draw(self: &Rc<Self>, page: LabelsPage) {
        let drawn = self.drawn.borrow().clone();
        let focused = page::focused_control(&self.ctx.window);
        let actions = self.actions();
        let picker_moved = drawn.as_ref().is_none_or(|before| {
            (
                &before.accounts,
                &before.selected,
                before.picker,
                before.work,
            ) != (&page.accounts, &page.selected, page.picker, page.work)
        });
        if picker_moved {
            clear(&self.picker);
            page::picker(&self.picker, &page, &actions);
        }
        if drawn
            .as_ref()
            .is_none_or(|before| before.outcome != page.outcome)
        {
            clear(&self.outcome);
            page::outcome(&self.outcome, page.outcome.as_ref());
        }
        let list_moved = drawn.as_ref().is_none_or(|before| {
            (
                before.state,
                &before.labels,
                &before.creating,
                before.add,
                &before.colours,
                before.kept,
                before.delete_note,
                &before.selected,
            ) != (
                page.state,
                &page.labels,
                &page.creating,
                page.add,
                &page.colours,
                page.kept,
                page.delete_note,
                &page.selected,
            )
        });
        if list_moved {
            clear(&self.list);
            page::list(&self.list, &page, &actions);
        }
        if let Some(name) = focused {
            page::focus_named(&self.body, &name);
        }
        // Before the frame is drawn, so quick work greys nothing for a frame.
        self.quiet.follow(self.body.upcast_ref(), page::runs(&page));
        self.drawn.replace(Some(page));
    }

    /// The controls' answers: each opens its question over the window, from the page the core
    /// holds when it is pressed.
    fn actions(&self) -> page::Actions {
        let (app, window, send) = (self.ctx.app.clone(), self.ctx.window.clone(), self.send());
        let sending = send.clone();
        let about = |ask: fn(&gtk::Window, &Arc<MailcalApp>, &LabelsPage, &str, &dialogs::Send)| {
            let (app, window, send) = (app.clone(), window.clone(), send.clone());
            Rc::new(move |label: String| ask(&window, &app, &app.labels_page(), &label, &send))
                as Rc<dyn Fn(String)>
        };
        let (create_app, create_window, create_send) = (app.clone(), window.clone(), send.clone());
        page::Actions {
            send: sending,
            create: Rc::new(move || {
                let page = create_app.labels_page();
                dialogs::create(&create_window, &create_app, &page, &create_send);
            }),
            rename: about(dialogs::rename),
            recolour: about(dialogs::recolour),
            delete: about(dialogs::delete),
        }
    }
}

fn clear(part: &gtk::Box) {
    while let Some(child) = part.first_child() {
        part.remove(&child);
    }
}

#[cfg(test)]
#[path = "labels_tests.rs"]
pub(crate) mod tests;
