//! Settings → Automatic replies, drawn from the core's `automatic_replies_page`
//! (`docs/automatic-replies.md`). Every control is drawn through [`controls`] and sends an
//! `AutomaticRepliesIntent`; the page keeps no copy of the reply and no rule of its own.
//!
//! The window asks the page to follow each `Surface::AutomaticReplies`, `Surface::Settings` and
//! `Surface::AccountPage` signal (the last for a sign-in the page offers). Each part is drawn again
//! only when what it reads moved, and the form changes in place while only what was typed moved,
//! so a field is never rewritten under the caret. A redraw waits while a list or a calendar is
//! open, and the focus goes back to the control that held it, found by its name.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::{AutomaticRepliesPage, BrowserSignIn, Intent};

use super::{
    PageContext, SettingsWindow, calendar_follow::Followers, page_box, per_account, redraw,
};
use crate::{
    l10n,
    ui::{AppInput, account_settings::AccountsInput, controls},
};

#[path = "automatic_replies_form.rs"]
mod form;
#[path = "automatic_replies_page.rs"]
mod page;
#[path = "automatic_replies_words.rs"]
mod words;

/// The category's name in the window's stack.
const CATEGORY: &str = "automatic-replies";
/// What every named control on the page starts with.
const NAMED: &str = "automatic-replies-";

/// What the window keeps of Settings → Automatic replies across its redraws: the page that
/// follows the core, and whether the page was opened since the category was last shown, so a
/// redraw of the window does not read every reply again.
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
    /// Brings Settings → Automatic replies to the core's record, once for each read the model
    /// counted.
    pub(in crate::ui) fn follow_automatic_replies(&self, read: u64) {
        self.automatic_replies.followers.follow(read);
    }
}

pub(super) fn page(ctx: &PageContext) -> gtk::Box {
    let content = page_box(l10n::settings_category_automatic_replies());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let parts = [(); 4].map(|()| gtk::Box::new(gtk::Orientation::Vertical, 18));
    for part in &parts {
        body.append(part);
    }
    content.append(&body);
    let [picker, outcome, state, form] = parts;
    let record = ctx.app.automatic_replies_page();
    let view = Rc::new(View {
        ctx: ctx.clone(),
        body,
        picker,
        outcome,
        state,
        form,
        drawn: RefCell::new(None),
        shown_form: RefCell::new(None),
        waiting_on: RefCell::new(None),
        said: Cell::new(record.outcome.as_ref().map_or(0, |outcome| outcome.serial)),
        owed: RefCell::new(None),
        quiet: controls::QuietHold::default(),
        handlers: RefCell::new(Vec::new()),
    });
    view.draw(record);
    let shown = ctx.automatic_replies.opened.clone();
    let closing = ctx.window.connect_close_request(move |_| {
        // Opened afresh next time the window shows it.
        shown.set(false);
        glib::Propagation::Proceed
    });
    view.handlers
        .borrow_mut()
        .push((ctx.window.clone().upcast(), closing));
    // Once the window holds its pages: the category stack is what says the page is shown.
    let weak = Rc::downgrade(&view);
    glib::idle_add_local_once(move || {
        if let Some(view) = weak.upgrade() {
            view.watch_category();
        }
    });
    let following = Rc::clone(&view);
    ctx.automatic_replies
        .followers
        .add(move || following.follow());
    content
}

struct View {
    ctx: PageContext,
    body: gtk::Box,
    picker: gtk::Box,
    outcome: gtk::Box,
    state: gtk::Box,
    form: gtk::Box,
    /// The page and the browser sign-in each part was drawn from.
    drawn: RefCell<Option<(AutomaticRepliesPage, Option<BrowserSignIn>)>>,
    shown_form: RefCell<Option<form::Form>>,
    waiting_on: RefCell<Option<glib::WeakRef<gtk::Popover>>>,
    /// The newest outcome said.
    said: Cell<u64>,
    /// The control the focus goes back to once it is drawn again and free.
    owed: RefCell<Option<String>>,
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
    /// Follows which category the window shows: showing this one reads every reply again, once
    /// for each time it is shown (`docs/automatic-replies.md` rule 4).
    fn watch_category(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let watched = per_account::watch_category(self.body.upcast_ref(), CATEGORY, move |shown| {
            if let Some(view) = weak.upgrade() {
                view.category_shown(shown);
            }
        });
        self.handlers.borrow_mut().extend(watched);
    }

    fn category_shown(self: &Rc<Self>, shown: bool) {
        let opened = &self.ctx.automatic_replies.opened;
        if !shown {
            opened.set(false);
            return;
        }
        if !opened.replace(true) {
            self.ctx.app.automatic_replies_page_opened();
        }
        self.follow();
    }

    fn follow(self: &Rc<Self>) {
        if !self.ctx.window.is_visible() {
            return;
        }
        let page = self.ctx.app.automatic_replies_page();
        if let Some(outcome) = page
            .outcome
            .as_ref()
            .filter(|outcome| outcome.serial > self.said.get())
        {
            self.said.set(outcome.serial);
            let said = words::outcome(outcome).join("\n");
            per_account::say_outcome(self.body.upcast_ref(), &said, outcome.transient);
        }
        let browser = self.browser(&page);
        if self.drawn.borrow().as_ref() == Some(&(page.clone(), browser.clone())) {
            return;
        }
        match redraw::open_popover(self.body.upcast_ref()) {
            Some(open) => self.wait_for(&open),
            None => self.draw(page),
        }
    }

    /// The browser sign-in the page's remedy started, while it is for the account shown.
    fn browser(&self, page: &AutomaticRepliesPage) -> Option<BrowserSignIn> {
        page.remedy?;
        self.ctx
            .app
            .browser_sign_in()
            .filter(|browser| Some(&browser.account) == page.selected.as_ref())
    }

    /// Follows again once `open` closes, on the next turn of the loop.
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
    fn draw(self: &Rc<Self>, page: AutomaticRepliesPage) {
        let browser = self.browser(&page);
        let drawn = self.drawn.borrow().clone();
        let before = drawn.as_ref().map(|(page, _)| page);
        let runs = page::runs(&page);
        // Before anything is drawn held, so quick work greys nothing for a frame.
        self.quiet.follow(self.body.upcast_ref(), runs);
        self.remember_focus();
        let actions = self.actions();
        if before.is_none_or(|before| picker_of(before) != picker_of(&page)) {
            clear(&self.picker);
            page::picker(&self.picker, &page, &actions);
        }
        if before.is_none_or(|before| before.outcome != page.outcome) {
            clear(&self.outcome);
            page::outcome(&self.outcome, page.outcome.as_ref());
        }
        let state_moved = drawn.as_ref().is_none_or(|(before, drawn_browser)| {
            *drawn_browser != browser
                || (
                    before.state,
                    before.remedy,
                    &before.selected,
                    before.refresh,
                ) != (page.state, page.remedy, &page.selected, page.refresh)
        });
        if state_moved {
            clear(&self.state);
            page::state(&self.state, &page, &actions);
        }
        self.draw_form(&page, before.and_then(|before| before.selected.as_ref()));
        self.put_focus_back(runs);
        self.drawn.replace(Some((page, browser)));
    }

    /// The form, in place where the same account's form only moved in what was typed.
    fn draw_form(&self, page: &AutomaticRepliesPage, selected_before: Option<&String>) {
        let mut shown = self.shown_form.borrow_mut();
        let Some(record) = &page.form else {
            clear(&self.form);
            *shown = None;
            return;
        };
        let same_account = selected_before == page.selected.as_ref();
        if same_account && shown.as_mut().is_some_and(|form| form.follow(record)) {
            return;
        }
        clear(&self.form);
        let send = self.send();
        *shown = Some(form::draw(&self.form, record, &send));
    }

    fn send(&self) -> page::Send {
        let app = self.ctx.app.clone();
        Rc::new(move |intent| app.dispatch(Intent::AutomaticReplies { intent }))
    }

    fn actions(&self) -> page::Actions {
        let sender = self.ctx.sender.clone();
        let (app, input) = (self.ctx.app.clone(), self.ctx.sender.clone());
        page::Actions {
            send: self.send(),
            sign_in: Rc::new(move |account| {
                sender.emit(AppInput::Accounts(AccountsInput::SignIn {
                    account,
                    adding: Vec::new(),
                }));
            }),
            waiting: Rc::new(move || {
                let page = app.automatic_replies_page();
                let browser = app
                    .browser_sign_in()
                    .filter(|browser| Some(&browser.account) == page.selected.as_ref())?;
                let name = page
                    .accounts
                    .iter()
                    .find(|account| account.account_id == browser.account)
                    .map_or_else(String::new, |account| account.email.clone());
                super::sign_in_section::waiting_row(&browser, &name, &input)
            }),
        }
    }

    /// Notes the named control holding the focus before a part is drawn again. While the focus is
    /// owed, the focus nowhere or outside the page is not the person's choice and changes nothing.
    fn remember_focus(&self) {
        let now = GtkWindowExt::focus(&self.ctx.window);
        let under = now.filter(|focus| focus.is_ancestor(&self.body));
        if under.is_none() && self.owed.borrow().is_some() {
            return;
        }
        self.owed
            .replace(under.and_then(|focus| named_from(&focus)));
    }

    /// Puts the focus back on the control it is owed to, once that control is drawn and free.
    /// Where it stays held after the work ended (Save once the reply is saved), the switch takes
    /// it.
    fn put_focus_back(&self, runs: bool) {
        let Some(name) = self.owed.borrow().clone() else {
            return;
        };
        let root = self.body.upcast_ref::<gtk::Widget>();
        let target = named(root, &name).filter(gtk::Widget::is_sensitive);
        let now = GtkWindowExt::focus(&self.ctx.window);
        let target = match target {
            Some(found) => found,
            None if runs => return,
            None => match named(root, "automatic-replies-switch") {
                Some(switch) if switch.is_sensitive() => switch,
                _ => {
                    self.owed.replace(None);
                    return;
                }
            },
        };
        self.owed.replace(None);
        if now.is_some_and(|focus| focus == target || focus.is_ancestor(&target)) {
            return;
        }
        match target.downcast_ref::<adw::EntryRow>() {
            Some(row) => {
                row.grab_focus_without_selecting();
            }
            None => {
                target.grab_focus();
            }
        }
    }
}

/// What the picker is drawn from.
fn picker_of(
    page: &AutomaticRepliesPage,
) -> (
    &[mailcal_bindings::AutomaticRepliesAccount],
    Option<&String>,
    mailcal_bindings::ControlState,
    mailcal_bindings::ControlState,
) {
    (
        &page.accounts,
        page.selected.as_ref(),
        page.picker,
        page.refresh,
    )
}

/// The name of the page's control `focus` is in.
fn named_from(focus: &gtk::Widget) -> Option<String> {
    std::iter::successors(Some(focus.clone()), gtk::Widget::parent)
        .map(|widget| widget.widget_name().to_string())
        .find(|name| name.starts_with(NAMED))
}

/// The widget named `name` under `root`.
fn named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            return Some(widget);
        }
        if let Some(found) = named(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn clear(part: &gtk::Box) {
    while let Some(child) = part.first_child() {
        part.remove(&child);
    }
}

#[cfg(test)]
#[path = "automatic_replies_tests.rs"]
pub(crate) mod tests;
