//! Settings → Rules, drawn from the core's `rules_page` and `rule_editor` (`docs/mail-rules.md`):
//! the account picker, the selected account's state or its rules with exactly the controls each
//! row offers, New rule, and what the last change came to. Every control is drawn through
//! [`controls`] and sends a `RulesIntent`; the page keeps no copy of a rule and no rule of its own.
//!
//! The window asks the page to follow each `Surface::Rules` and `Surface::Settings` signal: the
//! page is drawn again in place when what it reads differs from what it drew, keeping the focus,
//! and waits while a picker's list is open. While the core holds an editor open, it is drawn in
//! place of the window's detail, as the signature editor is, since a second toplevel can race
//! GTK's AT-SPI root enumeration.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::{Intent, RuleRow, RulesIntent, RulesListState, RulesPage};

use super::{PageContext, group, group_titled, page_box, redraw};
use crate::{
    l10n,
    ui::{controls, icons, mailbox::plain_text_row},
};

#[path = "rule_editor.rs"]
mod editor;
#[path = "rules_words.rs"]
mod words;

pub(super) fn rules(ctx: &PageContext) -> gtk::Box {
    let content = page_box(l10n::settings_category_rules());
    let body = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.append(&body);
    let page = ctx.app.rules_page();
    let view = Rc::new(View {
        ctx: ctx.clone(),
        body,
        drawn: RefCell::new(None),
        waiting_on: RefCell::new(None),
        editor: RefCell::new(None),
        said: Cell::new(page.outcome.as_ref().map_or(0, |outcome| outcome.serial)),
        closing: RefCell::new(None),
    });
    view.draw(page);
    let weak = Rc::downgrade(&view);
    let handler = ctx.window.connect_close_request(move |_| {
        if let Some(view) = weak.upgrade() {
            view.leave();
        }
        glib::Propagation::Proceed
    });
    view.closing.replace(Some(handler));
    // An editor the core holds open is drawn once the window holds its pages: it goes over them.
    let weak = Rc::downgrade(&view);
    glib::idle_add_local_once(move || {
        if let Some(view) = weak.upgrade() {
            view.follow();
        }
    });
    let following = Rc::clone(&view);
    ctx.rules.add(move || following.follow());
    content
}

struct View {
    ctx: PageContext,
    /// Everything under the heading, drawn again whole.
    body: gtk::Box,
    drawn: RefCell<Option<RulesPage>>,
    /// The open list a redraw waits for.
    waiting_on: RefCell<Option<glib::WeakRef<gtk::Popover>>>,
    editor: RefCell<Option<Rc<editor::Editor>>>,
    /// The newest outcome said to assistive technology.
    said: Cell<u64>,
    closing: RefCell<Option<glib::SignalHandlerId>>,
}

impl Drop for View {
    fn drop(&mut self) {
        if let Some(handler) = self.closing.take() {
            self.ctx.window.disconnect(handler);
        }
    }
}

impl View {
    fn send(&self) -> Rc<dyn Fn(RulesIntent)> {
        let app = self.ctx.app.clone();
        Rc::new(move |intent| app.dispatch(Intent::Rules { intent }))
    }

    fn follow(self: &Rc<Self>) {
        if !self.ctx.window.is_visible() {
            return;
        }
        let page = self.ctx.app.rules_page();
        self.follow_editor();
        if self.editor.borrow().is_none()
            && let Some(outcome) = page
                .outcome
                .as_ref()
                .filter(|outcome| outcome.serial > self.said.get())
        {
            self.said.set(outcome.serial);
            self.body.announce(
                &words::outcome(outcome).join("\n"),
                gtk::AccessibleAnnouncementPriority::Medium,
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

    /// Opens, follows or closes the editor as the core holds it.
    fn follow_editor(self: &Rc<Self>) {
        let record = self.ctx.app.rule_editor();
        let shown = self.editor.borrow().clone();
        match (record, shown) {
            (Some(record), Some(shown)) => shown.follow(record),
            (Some(record), None) => {
                let view = Rc::downgrade(self);
                let opened = editor::open(
                    &self.ctx.navigation,
                    &self.ctx.window,
                    record,
                    self.send(),
                    move || {
                        if let Some(view) = view.upgrade() {
                            view.follow();
                        }
                    },
                );
                self.editor.replace(Some(opened));
            }
            (None, Some(shown)) => {
                shown.close();
                self.editor.replace(None);
            }
            (None, None) => {}
        }
    }

    /// The window is closing: an editor open on it is closed without writing, as its Cancel
    /// would, since nothing on screen holds it any more.
    fn leave(&self) {
        if self
            .ctx
            .app
            .rule_editor()
            .is_some_and(|editor| editor.cancel.enabled)
        {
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

    fn draw(self: &Rc<Self>, page: RulesPage) {
        let focus = focus_key(&self.ctx.window, self.body.upcast_ref());
        while let Some(child) = self.body.first_child() {
            self.body.remove(&child);
        }
        let parent = self.ctx.window.clone();
        let send = self.send();
        let asked = send.clone();
        let actions = Actions {
            send,
            delete: Rc::new(move |rule| {
                let send = asked.clone();
                controls::confirm(
                    &parent,
                    l10n::rules_delete_title(),
                    l10n::rules_delete_message(),
                    l10n::rules_delete_confirm(),
                    move |confirmed| {
                        if confirmed {
                            send(RulesIntent::Delete { rule: rule.clone() });
                        }
                    },
                );
            }),
        };
        page_content(&self.body, &page, &actions);
        restore_focus(self.body.upcast_ref(), focus.as_deref());
        self.drawn.replace(Some(page));
    }
}

/// What the page's controls ask for: an intent, or a deletion, which is asked first.
struct Actions {
    send: Rc<dyn Fn(RulesIntent)>,
    delete: Rc<dyn Fn(String)>,
}

/// Draws `page` into `body`.
fn page_content(body: &gtk::Box, page: &RulesPage, actions: &Actions) {
    if page.accounts.is_empty() {
        let none = group_titled(l10n::rules_account());
        none.add(&text_row(l10n::settings_accounts_empty()));
        body.append(&none);
        return;
    }
    let picker = adw::PreferencesGroup::new();
    let labels = page.accounts.iter().map(words::account).collect::<Vec<_>>();
    let labels = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let selected = page
        .accounts
        .iter()
        .position(|account| Some(&account.account_id) == page.selected.as_ref())
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or_default();
    let ids = page
        .accounts
        .iter()
        .map(|account| account.account_id.clone())
        .collect::<Vec<_>>();
    let send = actions.send.clone();
    let row = controls::combo_row(
        l10n::rules_account(),
        &labels,
        selected,
        page.picker,
        move |index| {
            if let Some(account) = ids.get(index as usize) {
                send(RulesIntent::SelectAccount {
                    account: account.clone(),
                });
            }
        },
    );
    row.set_widget_name("rules-account");
    picker.add(&row);
    body.append(&picker);

    if let Some(outcome) = &page.outcome {
        body.append(&outcome_label(outcome));
    }
    match page.state {
        RulesListState::Loading => body.append(&loading()),
        RulesListState::NotConnected => body.append(&note(l10n::rules_not_connected())),
        RulesListState::NotOffered => body.append(&note(l10n::rules_not_offered())),
        RulesListState::Failed { failure } => {
            let failed = group(l10n::rules_read_failed(), words::failure(failure));
            let send = actions.send.clone();
            let again = controls::button(l10n::rules_try_again(), page.refresh, false, move || {
                send(RulesIntent::Refresh);
            });
            again.set_widget_name("rules-try-again");
            again.set_halign(gtk::Align::Start);
            failed.add(&again);
            body.append(&failed);
        }
        RulesListState::Listed => listed(body, page, actions),
    }
}

/// The selected account's rules, in the server's order, with Refresh and New rule.
fn listed(body: &gtk::Box, page: &RulesPage, actions: &Actions) {
    if page.inactive {
        body.append(&note(l10n::rules_inactive()));
    }
    let list = adw::PreferencesGroup::new();
    let send = actions.send.clone();
    let refresh = controls::button(l10n::rules_refresh(), page.refresh, false, move || {
        send(RulesIntent::Refresh);
    });
    refresh.set_widget_name("rules-refresh");
    list.set_header_suffix(Some(&refresh));
    if page.rules.is_empty() {
        list.add(&text_row(l10n::rules_empty()));
    }
    for (index, rule) in page.rules.iter().enumerate() {
        list.add(&rule_row(index, rule, actions));
    }
    body.append(&list);
    if let Some(add) = page.add {
        let send = actions.send.clone();
        let new = controls::button(l10n::rules_new(), add, false, move || {
            send(RulesIntent::New);
        });
        new.add_css_class("suggested-action");
        new.set_halign(gtk::Align::Start);
        new.set_widget_name("rules-new");
        body.append(&new);
    }
}

/// One rule: its name, what it does and what the server says of it, and exactly the controls it
/// offers. The row itself is not activatable: Delete sits beside it.
fn rule_row(index: usize, rule: &RuleRow, actions: &Actions) -> adw::ActionRow {
    let row = text_row(
        rule.name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(l10n::rules_unnamed()),
    );
    let mut lines = rule
        .summary
        .as_ref()
        .map(words::summary)
        .unwrap_or_default();
    if rule.made_elsewhere {
        lines.push(l10n::rules_made_elsewhere().to_owned());
    }
    if rule.in_error {
        lines.push(l10n::rules_in_error().to_owned());
        let mark = gtk::Image::from_icon_name(icons::WARNING);
        mark.add_css_class("warning");
        row.add_prefix(&mark);
    }
    if rule.read_only {
        lines.push(l10n::rules_read_only().to_owned());
    }
    row.set_subtitle(&lines.join("\n"));
    if !rule.enabled {
        let off = gtk::Label::new(Some(l10n::rules_off()));
        off.add_css_class("dim-label");
        row.add_suffix(&off);
    }
    let name = |control: &str| format!("rule-{index}-{control}");
    let intent = |make: fn(String) -> RulesIntent| {
        let (send, id) = (actions.send.clone(), rule.id.clone());
        move || send(make(id.clone()))
    };
    if let Some(toggle) = rule.toggle {
        let label = if rule.enabled {
            l10n::rules_turn_off()
        } else {
            l10n::rules_turn_on()
        };
        let button = controls::button(
            label,
            toggle,
            false,
            intent(|rule| RulesIntent::Toggle { rule }),
        );
        button.set_widget_name(&name("toggle"));
        row.add_suffix(&button);
    }
    if let Some(edit) = rule.edit {
        let button = controls::button(
            l10n::rules_edit(),
            edit,
            false,
            intent(|rule| RulesIntent::Edit { rule }),
        );
        button.set_widget_name(&name("edit"));
        row.add_suffix(&button);
    }
    let moves = [
        (rule.move_up, icons::MOVE_UP, l10n::rules_move_up(), "up"),
        (
            rule.move_down,
            icons::MOVE_DOWN,
            l10n::rules_move_down(),
            "down",
        ),
    ];
    for (control, icon, label, which) in moves {
        let Some(control) = control else {
            continue;
        };
        let make: fn(String) -> RulesIntent = if which == "up" {
            |rule| RulesIntent::MoveUp { rule }
        } else {
            |rule| RulesIntent::MoveDown { rule }
        };
        let button = controls::icon_button(icon, label, control, intent(make));
        button.set_widget_name(&name(which));
        row.add_suffix(&button);
    }
    if let Some(delete) = rule.delete {
        let (ask, id) = (actions.delete.clone(), rule.id.clone());
        let button =
            controls::icon_button(icons::REMOVE, l10n::rules_delete(), delete, move || {
                ask(id.clone());
            });
        button.set_widget_name(&name("delete"));
        row.add_suffix(&button);
    }
    row
}

/// What the last change came to, a line each; drawn as an error where it did not go as asked.
fn outcome_label(outcome: &mailcal_bindings::RulesOutcome) -> gtk::Label {
    let label = wrapped(&words::outcome(outcome).join("\n"));
    if words::is_failure(outcome) {
        label.add_css_class("error");
    }
    label
}

fn loading() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&adw::Spinner::new());
    line.append(&wrapped(l10n::rules_loading()));
    line
}

fn note(text: &str) -> gtk::Label {
    let label = wrapped(text);
    label.add_css_class("dim-label");
    label
}

fn wrapped(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label
}

/// A row whose title is text somebody else may have written, a rule's name or an address, so it
/// is never parsed as markup.
fn text_row(title: &str) -> adw::ActionRow {
    let row = plain_text_row();
    row.set_title(title);
    row
}

/// The name of the control under `root` holding the window's focus, where it carries one: what a
/// redraw puts the focus back on.
fn focus_key(window: &gtk::Window, root: &gtk::Widget) -> Option<String> {
    let focus = GtkWindowExt::focus(window)?;
    if !focus.is_ancestor(root) {
        return None;
    }
    std::iter::successors(Some(focus), gtk::Widget::parent)
        .map(|widget| widget.widget_name().to_string())
        .find(|name| name.starts_with("rule"))
}

/// Puts the focus back on the control named `key` under `root`, when the redraw drew it again.
/// A text field keeps what it holds unselected, with the caret at its end.
fn restore_focus(root: &gtk::Widget, key: Option<&str>) {
    let Some(found) = key.and_then(|key| named(root, key)) else {
        return;
    };
    if let Some(entry) = found.downcast_ref::<gtk::Entry>() {
        entry.grab_focus_without_selecting();
        entry.set_position(-1);
    } else {
        found.grab_focus();
    }
}

fn named(root: &gtk::Widget, key: &str) -> Option<gtk::Widget> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == key {
            return Some(widget);
        }
        if let Some(found) = named(&widget, key) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[cfg(test)]
#[path = "rules_tests.rs"]
pub(crate) mod tests;
