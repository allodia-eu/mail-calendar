//! Settings → Rules, drawn from the core's `rules_page` and `rule_editor` (`docs/mail-rules.md`).
//! Every control is drawn through [`controls`] and sends a `RulesIntent`; the page keeps no copy
//! of a rule and no rule of its own.
//!
//! The window asks the page to follow each `Surface::Rules`, `Surface::Settings` and
//! `Surface::AccountPage` signal (the last for a sign-in the page offers). Each of its three parts
//! is drawn again only when what it reads moved, so an account answering redraws the picker and
//! never takes a row's control from under a press, and a redraw waits while a list is open. The
//! focus is put back on the control that held it, found by the rule rather than its place. While
//! the core holds an editor open and Rules is the category shown, the editor is drawn in place of
//! the window's detail, as the signature editor is, since a second toplevel can race GTK's AT-SPI
//! root enumeration.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::{BrowserSignIn, Intent, RulesIntent, RulesPage};

use super::{PageContext, SettingsWindow, calendar_follow::Followers, page_box, redraw};
use crate::{
    l10n,
    ui::{AppInput, account_settings::AccountsInput, controls},
};

#[path = "rule_editor.rs"]
mod editor;
#[path = "rules_focus.rs"]
mod focus;
#[path = "rules_page.rs"]
mod page;
#[path = "rules_words.rs"]
mod words;

/// What the window keeps of Settings → Rules across its redraws: the page that follows the core,
/// and whether the page has asked the accounts since Rules was last opened, so a redraw of the
/// window does not ask them again.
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
    /// Brings Settings → Rules and an editor open on it to the core's records, once for each read
    /// the model counted.
    pub(in crate::ui) fn follow_rules(&self, read: u64) {
        self.rules.followers.follow(read);
    }
}

pub(super) fn rules(ctx: &PageContext) -> gtk::Box {
    let content = page_box(l10n::settings_category_rules());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let parts = [(); 3].map(|()| gtk::Box::new(gtk::Orientation::Vertical, 18));
    for part in &parts {
        body.append(part);
    }
    content.append(&body);
    let [picker, outcome, list] = parts;
    let page = ctx.app.rules_page();
    let view = Rc::new(View {
        ctx: ctx.clone(),
        body,
        picker,
        outcome,
        list,
        drawn: RefCell::new(None),
        keys: RefCell::new(Vec::new()),
        waiting_on: RefCell::new(None),
        editor: RefCell::new(None),
        said: Cell::new(page.outcome.as_ref().map_or(0, |outcome| outcome.serial)),
        focus: focus::Owed::default(),
        quiet: controls::QuietHold::default(),
        on_rules: Cell::new(false),
        returning: Cell::new(false),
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
    // Once the window holds its pages: the category stack is what says Rules is shown.
    let weak = Rc::downgrade(&view);
    glib::idle_add_local_once(move || {
        if let Some(view) = weak.upgrade() {
            view.watch_category();
        }
    });
    let following = Rc::clone(&view);
    ctx.rules.followers.add(move || following.follow());
    content
}

struct View {
    ctx: PageContext,
    body: gtk::Box,
    picker: gtk::Box,
    outcome: gtk::Box,
    list: gtk::Box,
    /// The page and the browser sign-in each part was drawn from.
    drawn: RefCell<Option<(RulesPage, Option<BrowserSignIn>)>>,
    /// What names each listed rule's controls (`page::keys`).
    keys: RefCell<Vec<String>>,
    waiting_on: RefCell<Option<glib::WeakRef<gtk::Popover>>>,
    editor: RefCell<Option<Rc<editor::Editor>>>,
    /// The newest outcome said to assistive technology.
    said: Cell<u64>,
    /// Where the focus goes back to once its control is free.
    focus: focus::Owed,
    /// How the controls work holds look while it is quick.
    quiet: controls::QuietHold,
    /// Rules is the category shown.
    on_rules: Cell<bool>,
    /// The editor is closing and the focus is to land on the page: the focus it held is not the
    /// page's to forget.
    returning: Cell<bool>,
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
    fn send(&self) -> Rc<dyn Fn(RulesIntent)> {
        let app = self.ctx.app.clone();
        Rc::new(move |intent| app.dispatch(Intent::Rules { intent }))
    }

    /// Follows which category the window shows: opening Rules asks the accounts again, once for
    /// each time it is opened (`docs/mail-rules.md` rule 4).
    fn watch_category(self: &Rc<Self>) {
        let Some(stack) = std::iter::successors(self.body.parent(), gtk::Widget::parent)
            .find_map(|widget| widget.downcast::<gtk::Stack>().ok())
        else {
            return;
        };
        let weak = Rc::downgrade(self);
        let handler = stack.connect_visible_child_name_notify(move |stack| {
            if let Some(view) = weak.upgrade() {
                view.category_shown(stack.visible_child_name().as_deref() == Some("rules"));
            }
        });
        self.category_shown(stack.visible_child_name().as_deref() == Some("rules"));
        self.handlers.borrow_mut().push((stack.upcast(), handler));
    }

    fn category_shown(self: &Rc<Self>, shown: bool) {
        self.on_rules.set(shown);
        if !shown {
            if self.ctx.rules.opened.replace(false) {
                self.ctx.app.rules_page_closed();
            }
            return;
        }
        if !self.ctx.rules.opened.replace(true) {
            self.ctx.app.rules_page_opened();
        }
        self.follow();
    }

    fn follow(self: &Rc<Self>) {
        if !self.ctx.window.is_visible() {
            return;
        }
        let page = self.ctx.app.rules_page();
        self.follow_editor(&page);
        if self.editor.borrow().is_none()
            && let Some(outcome) = page
                .outcome
                .as_ref()
                .filter(|outcome| outcome.serial > self.said.get())
        {
            self.said.set(outcome.serial);
            let said = words::outcome(outcome).join("\n");
            match self.toasts().filter(|_| outcome.transient) {
                // A confirmation takes no room on the page: a toast, which says itself.
                Some(toasts) => {
                    let toast = adw::Toast::new(&said);
                    toast.set_use_markup(false);
                    toasts.add_toast(toast);
                }
                None => self
                    .body
                    .announce(&said, gtk::AccessibleAnnouncementPriority::Medium),
            }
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

    /// Where the Settings window shows its toasts.
    fn toasts(&self) -> Option<adw::ToastOverlay> {
        self.body
            .ancestor(adw::ToastOverlay::static_type())
            .and_downcast()
    }

    /// The browser sign-in the page's remedy started, while it is for the account shown.
    fn browser(&self, page: &RulesPage) -> Option<BrowserSignIn> {
        page.remedy?;
        self.ctx
            .app
            .browser_sign_in()
            .filter(|browser| Some(&browser.account) == page.selected.as_ref())
    }

    /// Opens, follows or closes the editor as the core holds it; opened only while Rules is the
    /// category shown.
    fn follow_editor(self: &Rc<Self>, page: &RulesPage) {
        let record = self.ctx.app.rule_editor();
        let shown = self.editor.borrow().clone();
        match (record, shown) {
            (Some(record), Some(shown)) => shown.follow(record),
            (Some(record), None) if self.on_rules.get() => {
                let view = Rc::downgrade(self);
                let ctx = &self.ctx;
                let opened = editor::open(&ctx.navigation, &ctx.window, record, self.send(), {
                    move || {
                        if let Some(view) = view.upgrade() {
                            view.follow();
                        }
                    }
                });
                self.editor.replace(Some(opened));
            }
            (None, Some(shown)) => {
                shown.close();
                self.editor.replace(None);
                self.focus.owe(focus::after_editor(page));
                self.returning.set(true);
                // After the editor's own close, which puts the page back on the next turn.
                let view = Rc::downgrade(self);
                glib::idle_add_local_once(move || {
                    if let Some(view) = view.upgrade() {
                        view.returning.set(false);
                        view.put_focus_back();
                    }
                });
            }
            _ => {}
        }
    }

    /// The window is closing: an editor open on it is closed without writing, as its Cancel
    /// would (never held: one pressed during a save closes the editor once the save ends), and
    /// Rules counts as opened afresh next time.
    fn leave(&self) {
        if self.ctx.rules.opened.replace(false) {
            self.ctx.app.rules_page_closed();
        }
        if self.ctx.app.rule_editor().is_some() {
            (self.send())(RulesIntent::Cancel);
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
    fn draw(self: &Rc<Self>, page: RulesPage) {
        let browser = self.browser(&page);
        let drawn = self.drawn.borrow().clone();
        let before = drawn.as_ref().map(|(page, _)| page);
        // Before anything is drawn held, so quick work greys nothing for a frame.
        self.quiet.follow(self.body.upcast_ref(), page::runs(&page));
        self.remember_focus();
        let actions = self.actions();
        let picker_moved = before.is_none_or(|before| {
            (
                &before.accounts,
                &before.selected,
                before.picker,
                before.refresh,
            ) != (&page.accounts, &page.selected, page.picker, page.refresh)
        });
        if picker_moved {
            clear(&self.picker);
            page::picker(&self.picker, &page, &actions);
        }
        if before.is_none_or(|before| before.outcome != page.outcome) {
            clear(&self.outcome);
            page::outcome(&self.outcome, page.outcome.as_ref());
        }
        let list_moved = drawn.as_ref().is_none_or(|(before, drawn_browser)| {
            *drawn_browser != browser
                || (before.state, &before.rules, before.inactive, before.add)
                    != (page.state, &page.rules, page.inactive, page.add)
                || (before.remedy, &before.selected) != (page.remedy, &page.selected)
        });
        if list_moved {
            let keys = page::keys(&page.rules);
            clear(&self.list);
            page::list(&self.list, &page, &keys, &actions);
            self.keys.replace(keys);
        }
        self.put_focus_back();
        self.drawn.replace(Some((page, browser)));
    }

    fn actions(self: &Rc<Self>) -> page::Actions {
        let parent = self.ctx.window.clone();
        let send = self.send();
        let asked = send.clone();
        let sender = self.ctx.sender.clone();
        let (app, input) = (self.ctx.app.clone(), self.ctx.sender.clone());
        page::Actions {
            send,
            delete: Rc::new(move |rule, name| {
                let send = asked.clone();
                controls::confirm(
                    &parent,
                    &words::delete_title(name.as_deref()),
                    l10n::rules_delete_message(),
                    l10n::rules_delete_confirm(),
                    move |confirmed| {
                        if confirmed {
                            send(RulesIntent::Delete { rule: rule.clone() });
                        }
                    },
                );
            }),
            sign_in: Rc::new(move |account| {
                sender.emit(AppInput::Accounts(AccountsInput::SignIn {
                    account,
                    adding: Vec::new(),
                }));
            }),
            waiting: Rc::new(move || {
                let page = app.rules_page();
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

    /// Notes where the focus is before a part is drawn again ([`focus::Owed::remember`]); not
    /// while the editor is closing, whose focus is not the page's.
    fn remember_focus(&self) {
        if !self.returning.get() {
            let keys = self.keys.borrow().clone();
            self.focus
                .remember(&self.ctx.window, self.body.upcast_ref(), &keys);
        }
    }

    fn put_focus_back(&self) {
        let keys = self.keys.borrow().clone();
        self.focus
            .put_back(&self.ctx.window, self.body.upcast_ref(), &keys);
    }
}

fn clear(part: &gtk::Box) {
    while let Some(child) = part.first_child() {
        part.remove(&child);
    }
}

#[cfg(test)]
#[path = "rules_focus_sequence_tests.rs"]
mod focus_sequence_tests;
#[cfg(test)]
#[path = "rules_focus_tests.rs"]
mod focus_tests;
#[cfg(test)]
#[path = "rules_tests.rs"]
pub(crate) mod tests;
