//! What the Settings pages about one account's mail on its server share (Rules, Automatic
//! replies): the account picker with Refresh on its row, what the last change came to (a toast
//! for a confirmation, a line on the page for every other), Sign in again where the account's
//! grant lacks a permission, and following whether the page's category is the one shown.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use mailcal_bindings::ControlState;

use crate::ui::{controls, settings::group_titled};

/// Between an account's address and what it offers, in the picker.
const BETWEEN: &str = " · ";

/// An account as a picker lists it: its address, and what it offers where that is not the
/// page's subject.
pub(super) fn account_label(email: &str, offer: Option<&str>) -> String {
    match offer {
        Some(said) => format!("{email}{BETWEEN}{said}"),
        None => email.to_owned(),
    }
}

/// A page's account picker, as its record draws it.
pub(super) struct Picker<'a> {
    /// What names the picker's controls: `{name}-account`, `{name}-refresh`.
    pub(super) name: &'a str,
    pub(super) title: &'a str,
    /// Every account, by id, with its label.
    pub(super) accounts: Vec<(String, String)>,
    pub(super) selected: Option<&'a str>,
    pub(super) control: ControlState,
    pub(super) refresh_label: &'a str,
    pub(super) refresh: ControlState,
}

/// The picker, when any account is listed: every account with what it offers, and Refresh on its
/// row, drawn as the record says whatever the account's state, since it reads the account picked
/// here again.
pub(super) fn picker(
    part: &gtk::Box,
    picker: Picker<'_>,
    select: impl Fn(String) + 'static,
    refresh: impl Fn() + 'static,
) {
    if picker.accounts.is_empty() {
        return;
    }
    let group = adw::PreferencesGroup::new();
    let (ids, labels): (Vec<String>, Vec<String>) = picker.accounts.into_iter().unzip();
    let labels = labels.iter().map(String::as_str).collect::<Vec<_>>();
    let selected = ids
        .iter()
        .position(|id| Some(id.as_str()) == picker.selected)
        .and_then(|index| u32::try_from(index).ok())
        .unwrap_or_default();
    let row = controls::combo_row(
        picker.title,
        &labels,
        selected,
        picker.control,
        move |index| {
            if let Some(account) = ids.get(index as usize) {
                select(account.clone());
            }
        },
    );
    row.set_widget_name(&format!("{}-account", picker.name));
    let button = controls::button(picker.refresh_label, picker.refresh, false, refresh);
    button.set_widget_name(&format!("{}-refresh", picker.name));
    row.add_suffix(&button);
    group.add(&row);
    part.append(&group);
}

/// What the last change came to, a line each, where it lasts; drawn as an error where it did not
/// go as asked.
pub(super) fn outcome_line(part: &gtk::Box, lines: &[String], failure: bool) {
    let label = wrapped(&lines.join("\n"));
    if failure {
        label.add_css_class("error");
    }
    part.append(&label);
}

/// Says a new outcome once: a confirmation as a toast, which takes no room on the page and says
/// itself; every other to assistive technology, beside the line the page draws for it.
pub(super) fn say_outcome(body: &gtk::Widget, said: &str, transient: bool) {
    let toasts = body
        .ancestor(adw::ToastOverlay::static_type())
        .and_downcast::<adw::ToastOverlay>()
        .filter(|_| transient);
    match toasts {
        Some(toasts) => {
            let toast = adw::Toast::new(said);
            toast.set_use_markup(false);
            toasts.add_toast(toast);
        }
        None => body.announce(said, gtk::AccessibleAnnouncementPriority::Medium),
    }
}

/// Signing the account in again, where its grant lacks the permission the page needs: the
/// account page's own sign-in, and the line saying where it waits. Its button is named
/// `{name}-sign-in-again`.
pub(super) fn sign_in_again(
    name: &str,
    (title, hint): (&str, &str),
    account: String,
    sign_in: Rc<dyn Fn(String)>,
    waiting: Option<adw::ActionRow>,
) -> adw::PreferencesGroup {
    let remedy = group_titled(title);
    remedy.set_description(Some(glib::markup_escape_text(hint).as_str()));
    // The sign-in replaces one still out, so a press is never refused; where it waits is the
    // row beneath, which the core's record draws.
    let free = ControlState {
        enabled: true,
        running: false,
    };
    let button = controls::button(title, free, false, move || sign_in(account.clone()));
    button.add_css_class("suggested-action");
    button.set_widget_name(&format!("{name}-sign-in-again"));
    remedy.set_header_suffix(Some(&button));
    if let Some(waiting) = waiting {
        remedy.add(&waiting);
    }
    remedy
}

/// Tells `shown` whether the category stack around `body` shows the page named `name`, now and
/// each time it moves; the handler to disconnect when the page goes.
pub(super) fn watch_category(
    body: &gtk::Widget,
    name: &'static str,
    shown: impl Fn(bool) + 'static,
) -> Option<(gtk::Widget, glib::SignalHandlerId)> {
    let stack = std::iter::successors(body.parent(), gtk::Widget::parent)
        .find_map(|widget| widget.downcast::<gtk::Stack>().ok())?;
    let shown = Rc::new(shown);
    let moved = Rc::clone(&shown);
    let handler = stack.connect_visible_child_name_notify(move |stack| {
        moved(stack.visible_child_name().as_deref() == Some(name));
    });
    shown(stack.visible_child_name().as_deref() == Some(name));
    Some((stack.upcast(), handler))
}

pub(super) fn wrapped(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_xalign(0.0);
    label
}

/// A line that says what the page holds, as a remark beside it.
pub(super) fn note(text: &str) -> gtk::Label {
    let label = wrapped(text);
    label.add_css_class("dim-label");
    label
}

/// The page's spinner, with what it waits for.
pub(super) fn loading(text: &str) -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&adw::Spinner::new());
    line.append(&wrapped(text));
    line
}
