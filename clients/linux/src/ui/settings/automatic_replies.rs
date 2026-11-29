//! Settings → Automatic replies, drawn from the core's `automatic_replies_page`
//! (`docs/automatic-replies.md`). Every control is drawn through [`controls`] and sends an
//! `AutomaticRepliesIntent`; the page keeps no copy of the reply and no rule of its own.
//!
//! The window asks the page to follow each `Surface::AutomaticReplies`, `Surface::Settings` and
//! `Surface::AccountPage` signal (the last for a sign-in the page offers). Each part is drawn again
//! only when what it reads moved, and the form changes in place while only what was typed moved,
//! so a field is never rewritten under the caret; the message's editor is never drawn again at all.
//! A redraw waits while a list or a calendar is open, and the focus goes back to the control that
//! held it, found by its name.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::{AutomaticRepliesIntent, AutomaticRepliesPage, BrowserSignIn};

use super::{
    PageContext, SettingsWindow, calendar_follow::Followers, page_box, per_account, redraw,
};
use crate::{l10n, ui::controls};

#[path = "automatic_replies_form.rs"]
mod form;
#[path = "automatic_replies_host.rs"]
mod host;
#[path = "automatic_replies_message.rs"]
mod message;
#[path = "automatic_replies_page.rs"]
mod page;
#[path = "automatic_replies_sync.rs"]
mod sync;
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
    let host = Rc::new(host::App {
        app: ctx.app.clone(),
        sender: ctx.sender.clone(),
    });
    let (content, view) = build(host, &ctx.window, ctx.automatic_replies.opened.clone());
    ctx.automatic_replies.followers.add(move || view.follow());
    content
}

/// The page over `host` in `window`; `opened` says whether it was opened since the category was
/// last shown.
fn build(
    host: Rc<dyn host::Host>,
    window: &gtk::Window,
    opened: Rc<Cell<bool>>,
) -> (gtk::Box, Rc<View>) {
    let content = page_box(l10n::settings_category_automatic_replies());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let parts = [(); 6].map(|()| gtk::Box::new(gtk::Orientation::Vertical, 18));
    for part in &parts {
        body.append(part);
    }
    content.append(&body);
    let [picker, outcome, state, head, message, tail] = parts;
    let record = host.page();
    let view = Rc::new(View {
        host,
        window: window.clone(),
        opened: opened.clone(),
        body,
        picker,
        outcome,
        state,
        head,
        message,
        tail,
        editor: RefCell::new(None),
        drawn: RefCell::new(None),
        shown_form: RefCell::new(None),
        caret: Cell::new(None),
        waiting_on: RefCell::new(None),
        said: Cell::new(record.outcome.as_ref().map_or(0, |outcome| outcome.serial)),
        owed: RefCell::new(None),
        quiet: controls::QuietHold::new(NAMED),
        handlers: RefCell::new(Vec::new()),
    });
    view.draw(record);
    let closing = window.connect_close_request(move |_| {
        // Opened afresh next time the window shows it.
        opened.set(false);
        glib::Propagation::Proceed
    });
    view.handlers
        .borrow_mut()
        .push((window.clone().upcast(), closing));
    // Once the window holds its pages: the category stack is what says the page is shown.
    let weak = Rc::downgrade(&view);
    glib::idle_add_local_once(move || {
        if let Some(view) = weak.upgrade() {
            view.watch_category();
        }
    });
    (content, view)
}

/// What the page and its drawn parts were drawn from: the page, the browser sign-in and the clock.
type Drawn = (AutomaticRepliesPage, Option<BrowserSignIn>, bool);

struct View {
    host: Rc<dyn host::Host>,
    window: gtk::Window,
    /// The page was opened since the category was last shown.
    opened: Rc<Cell<bool>>,
    body: gtk::Box,
    picker: gtk::Box,
    outcome: gtk::Box,
    state: gtk::Box,
    /// The form above the message, the message, and the form below it.
    head: gtk::Box,
    message: gtk::Box,
    tail: gtk::Box,
    /// The message's editor, built with the first form.
    editor: RefCell<Option<Rc<message::Message>>>,
    drawn: RefCell<Option<Drawn>>,
    shown_form: RefCell<Option<form::Form>>,
    /// The caret of the subject, while the form is drawn again whole.
    caret: Cell<Option<form::Caret>>,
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
        if !shown {
            self.opened.set(false);
            return;
        }
        if !self.opened.replace(true) {
            self.host.opened();
        }
        self.follow();
    }

    fn follow(self: &Rc<Self>) {
        if !self.window.is_visible() {
            return;
        }
        let page = self.host.page();
        if let Some(outcome) = page
            .outcome
            .as_ref()
            .filter(|outcome| outcome.serial > self.said.get())
        {
            self.said.set(outcome.serial);
            let said = words::outcome(outcome).join("\n");
            self.host
                .say(self.body.upcast_ref(), &said, outcome.transient);
        }
        let drawn = (page.clone(), self.browser(&page), self.host.use_24_hour());
        if self.drawn.borrow().as_ref() == Some(&drawn) {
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
        self.host
            .browser()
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
        let use_24_hour = self.host.use_24_hour();
        let drawn = self.drawn.borrow().clone();
        let before = drawn.as_ref().map(|(page, ..)| page);
        let runs = page::runs(&page);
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
        let state_moved = drawn.as_ref().is_none_or(|(before, drawn_browser, _)| {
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
        let selected_before = before.and_then(|before| before.selected.as_ref());
        self.draw_form(&page, selected_before, use_24_hour);
        self.put_focus_back(runs);
        if let Some(caret) = self.caret.take()
            && let Some(form) = self.shown_form.borrow().as_ref()
        {
            form.restore(caret);
        }
        // Before the frame is drawn, so quick work greys nothing for a frame.
        self.quiet.follow(self.body.upcast_ref(), runs);
        self.drawn.replace(Some((page, browser, use_24_hour)));
    }

    /// The form, in place where the same account's form only moved in what was typed; drawn
    /// again whole, it keeps the caret of the subject and does not say a standing refusal again.
    /// The message's editor follows on its own and stays where it is.
    fn draw_form(
        self: &Rc<Self>,
        page: &AutomaticRepliesPage,
        selected_before: Option<&String>,
        use_24_hour: bool,
    ) {
        let mut shown = self.shown_form.borrow_mut();
        let Some(record) = &page.form else {
            clear(&self.head);
            clear(&self.tail);
            self.message.set_visible(false);
            *shown = None;
            return;
        };
        self.message.set_visible(true);
        self.editor().follow(&record.message);
        let same = shown
            .as_ref()
            .filter(|_| selected_before == page.selected.as_ref());
        let refusal_before = same.and_then(form::Form::refusal);
        self.caret.set(same.and_then(form::Form::caret));
        if same.is_some()
            && shown
                .as_mut()
                .is_some_and(|form| form.follow(record, use_24_hour))
        {
            self.caret.set(None);
            return;
        }
        clear(&self.head);
        clear(&self.tail);
        let drawing = form::Drawing {
            use_24_hour,
            refusal_before,
        };
        let parts = form::Parts {
            head: &self.head,
            tail: &self.tail,
        };
        *shown = Some(form::draw(&parts, record, &self.send(), drawing));
    }

    /// The message's editor, built the first time a form is drawn.
    fn editor(self: &Rc<Self>) -> Rc<message::Message> {
        if let Some(editor) = self.editor.borrow().as_ref() {
            return Rc::clone(editor);
        }
        let host = Rc::clone(&self.host);
        let sends = Rc::clone(&self.host);
        let editor = message::Message::new(
            self.host.editor(),
            move |web| host.load_editor(web),
            Rc::new(move |intent| sends.send(intent)),
        );
        self.message.append(editor.widget());
        self.editor.replace(Some(Rc::clone(&editor)));
        editor
    }

    /// Sends an intent, looked up through the page when it is sent.
    fn send(self: &Rc<Self>) -> page::Send {
        let view = Rc::downgrade(self);
        Rc::new(move |intent| {
            if let Some(view) = view.upgrade() {
                view.dispatch(intent);
            }
        })
    }

    /// Sends `intent`; Save, Discard and another account only once what was written in the
    /// message is sent, so none goes before the last keystrokes.
    fn dispatch(&self, intent: AutomaticRepliesIntent) {
        let editor = self.editor.borrow().clone();
        let waits = matches!(
            intent,
            AutomaticRepliesIntent::Save
                | AutomaticRepliesIntent::Discard
                | AutomaticRepliesIntent::SelectAccount { .. }
        );
        match editor.filter(|_| waits) {
            Some(editor) => {
                let host = Rc::clone(&self.host);
                editor.flush(move || host.send(intent));
            }
            None => self.host.send(intent),
        }
    }

    fn actions(self: &Rc<Self>) -> page::Actions {
        let (signing, waiting) = (Rc::clone(&self.host), Rc::clone(&self.host));
        page::Actions {
            send: self.send(),
            sign_in: Rc::new(move |account| signing.sign_in(account)),
            waiting: Rc::new(move || waiting.waiting()),
        }
    }

    /// Notes the named control holding the focus before a part is drawn again. While the focus is
    /// owed, the focus nowhere or outside the page is not the person's choice and changes nothing.
    fn remember_focus(&self) {
        let now = GtkWindowExt::focus(&self.window);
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
        let now = GtkWindowExt::focus(&self.window);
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
