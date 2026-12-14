//! The mail-search chrome: the field in the window's header bar, with the scope menu at its start
//! and the search form at its end; the recent searches under the field; and the horizon line over
//! the message list while a search runs.
//!
//! The field is always on screen, as it is beside the contacts list and in the other desktop
//! clients; search is a mode over the list, so leaving it is emptying the field rather than
//! dismissing a surface. So are the scope menu and the form: a scope can be chosen before
//! anything is typed, and the form can be where a search starts.

use std::rc::Rc;

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;
use mailcal_bindings::MailboxListSnapshot;

use super::{
    super::{AppInput, search_actions::SearchInput},
    form::SearchOptions,
    model::{SearchState, horizon_label},
    recent::RecentSearches,
    scope::ScopeMenu,
};
use crate::l10n;

/// How long typing has to settle before the query is dispatched.
///
/// A search is a full-text query per account plus a store read per hit; roughly a second on a
/// real multi-account device; so one per keystroke stacks searches that then fight each other for
/// the same store (`docs/search.md`). `GtkSearchEntry` already debounces; this only moves its
/// 150 ms default onto the number the contract names, so every client waits the same beat.
const SEARCH_DELAY_MS: u32 = 250;

/// The widest the field and its two menus grow, in a wide window; a narrower one shrinks them.
const SEARCH_MAX_WIDTH: i32 = 640;

pub(crate) struct SearchBar {
    root: adw::Clamp,
    entry: gtk::SearchEntry,
    scope: ScopeMenu,
    recent: Rc<RecentSearches>,
    options: SearchOptions,
    details: gtk::Revealer,
    horizon: gtk::Label,
    sender: relm4::Sender<AppInput>,
    /// The fill last written into the field.
    filled: std::cell::Cell<u64>,
}

impl SearchBar {
    pub(crate) fn new(sender: &relm4::Sender<AppInput>) -> Self {
        let entry = gtk::SearchEntry::new();
        entry.set_placeholder_text(Some(l10n::search_placeholder()));
        entry.update_property(&[AccessibleProperty::Label(l10n::search_placeholder())]);
        entry.set_search_delay(SEARCH_DELAY_MS);
        entry.set_hexpand(true);
        entry.set_width_request(320);
        let recent = RecentSearches::new(&entry, sender);
        connect_field(&entry, &recent, sender);

        let scope = ScopeMenu::new(sender);
        let options = SearchOptions::new(sender);
        let linked = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        linked.add_css_class("linked");
        linked.set_margin_top(6);
        linked.set_margin_bottom(6);
        linked.append(scope.widget());
        linked.append(&entry);
        linked.append(options.widget());
        let root = adw::Clamp::new();
        root.set_maximum_size(SEARCH_MAX_WIDTH);
        root.set_tightening_threshold(SEARCH_MAX_WIDTH);
        root.set_child(Some(&linked));

        let horizon = gtk::Label::new(None);
        horizon.set_xalign(0.0);
        horizon.set_wrap(true);
        horizon.add_css_class("caption");
        horizon.add_css_class("dim-label");
        // A statement the user cannot act on is half the value: search finds only what sync depth
        // kept, and the depth is a setting, so the line carries the way to it.
        let change = gtk::Button::with_label(l10n::search_horizon_change());
        change.add_css_class("flat");
        change.add_css_class("link");
        // The sentence wraps to two lines in a narrow pane; bottom-aligned, the link reads as the
        // end of it rather than floating beside the break.
        change.set_valign(gtk::Align::End);
        let input = sender.clone();
        change.connect_clicked(move |_| input.emit(AppInput::OpenSyncDepthSettings));
        let horizon_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        horizon_row.set_margin_bottom(6);
        horizon_row.set_margin_start(12);
        horizon_row.set_margin_end(12);
        horizon_row.append(&horizon);
        horizon_row.append(&change);
        let details = gtk::Revealer::new();
        details.set_child(Some(&horizon_row));

        Self {
            root,
            entry,
            scope,
            recent,
            options,
            details,
            horizon,
            sender: sender.clone(),
            filled: std::cell::Cell::new(0),
        }
    }

    /// The field with its scope menu and form button: the header bar's centred item.
    pub(crate) fn widget(&self) -> &adw::Clamp {
        &self.root
    }

    #[cfg(test)]
    fn linked(&self) -> gtk::Widget {
        self.root.child().expect("the linked field and menus")
    }

    #[cfg(test)]
    pub(crate) fn entry(&self) -> &gtk::SearchEntry {
        &self.entry
    }

    #[cfg(test)]
    pub(crate) fn scope_button(&self) -> &gtk::MenuButton {
        self.scope.widget()
    }

    pub(crate) fn details(&self) -> &gtk::Revealer {
        &self.details
    }

    /// Brings the chrome to what the model and the core's snapshot say.
    ///
    /// **The field is the exception.** A search is asynchronous: the query goes out, the core
    /// searches, and the snapshot arrives a moment later; by which time the typing has moved on.
    /// Writing the model's query back into the field then discards whatever arrived since and
    /// leaves the cursor at position 0. So the field is written only when the model says to, once
    /// per submitted form, and the one place a query is cleared without a keystroke; Escape;
    /// clears the field there, in the same action.
    pub(crate) fn render(&self, state: &SearchState, snapshot: &MailboxListSnapshot) {
        let (fill, text) = state.fill();
        if *fill != self.filled.get() {
            self.filled.set(*fill);
            self.recent.dismiss();
            self.entry.set_text(text);
            self.entry.set_position(-1);
        }
        self.scope.render(&snapshot.search_scopes);
        self.options.render(state.form(), &snapshot.search_scopes);
        self.recent
            .render(state.recent(), &self.entry, &self.sender);
        match horizon_label(snapshot.search_horizon.as_ref()).filter(|_| state.is_active()) {
            Some(text) => {
                self.horizon.set_text(&text);
                self.details.set_reveal_child(true);
            }
            None => self.details.set_reveal_child(false),
        }
    }
}

/// What the field does beyond typing: Enter, Escape, the arrow keys over the recent searches, and
/// asking for them when it is focused or pressed while empty.
fn connect_field(
    entry: &gtk::SearchEntry,
    recent: &Rc<RecentSearches>,
    sender: &relm4::Sender<AppInput>,
) {
    let input = sender.clone();
    entry.connect_search_changed(move |entry| {
        input.emit(AppInput::Search(SearchInput::Typed(
            entry.text().to_string(),
        )));
    });
    // Shown again once the field is emptied by hand, put away by the first character typed: on
    // every change rather than the debounced one, so the list never covers what is being typed.
    let (input, list) = (sender.clone(), Rc::clone(recent));
    entry.connect_changed(move |entry| {
        if entry.text().is_empty() {
            if holds_focus(entry) {
                ask(&list, &input);
            }
        } else {
            list.dismiss();
        }
    });
    let (input, list) = (sender.clone(), Rc::clone(recent));
    entry.connect_activate(move |entry| {
        if list.is_shown() && list.pick_highlighted(entry, &input) {
            return;
        }
        list.dismiss();
        let query = entry.text().to_string();
        if !query.trim().is_empty() {
            input.emit(AppInput::Search(SearchInput::Submit(query)));
        }
    });
    // Escape. `GtkSearchEntry` raises it as a signal of its own, so this needs no key controller.
    // With the recent searches showing it puts them away; otherwise it leaves search, emptied
    // here rather than on the next render, because this is a moment the query changes without a
    // keystroke behind it, and dispatched outright rather than via the debounce.
    let (input, list) = (sender.clone(), Rc::clone(recent));
    entry.connect_stop_search(move |entry| {
        if list.is_shown() {
            list.dismiss();
            return;
        }
        entry.set_text("");
        input.emit(AppInput::Search(SearchInput::Typed(String::new())));
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let list = Rc::clone(recent);
    keys.connect_key_pressed(move |_, key, _, _| {
        let by = match key {
            gtk::gdk::Key::Down => 1,
            gtk::gdk::Key::Up => -1,
            _ => return gtk::glib::Propagation::Proceed,
        };
        if !list.is_shown() {
            return gtk::glib::Propagation::Proceed;
        }
        list.step(by);
        gtk::glib::Propagation::Stop
    });
    entry.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    let (input, list, field) = (sender.clone(), Rc::clone(recent), entry.clone());
    focus.connect_enter(move |_| {
        if field.text().is_empty() {
            ask(&list, &input);
        }
    });
    // A window that stops being the active one reports a leave too, with the caret still in the
    // field; only a caret that moved elsewhere puts the list away.
    let (list, field) = (Rc::clone(recent), entry.clone());
    focus.connect_leave(move |_| {
        if !holds_focus(&field) {
            list.dismiss();
        }
    });
    entry.add_controller(focus);
    let press = gtk::GestureClick::new();
    let (input, list, field) = (sender.clone(), Rc::clone(recent), entry.clone());
    press.connect_released(move |_, _, _, _| {
        if field.text().is_empty() && !list.is_shown() {
            ask(&list, &input);
        }
    });
    entry.add_controller(press);
    dismiss_on_press_elsewhere(entry, recent);
}

/// Puts the list away on a press anywhere in the window but the field. Selecting a message leaves
/// the caret where it was, so no focus change would say the person moved on.
fn dismiss_on_press_elsewhere(entry: &gtk::SearchEntry, recent: &Rc<RecentSearches>) {
    let watched = std::cell::Cell::new(false);
    let list = Rc::clone(recent);
    entry.connect_map(move |field| {
        let Some(window) = field.root().filter(|_| !watched.replace(true)) else {
            return;
        };
        let press = gtk::GestureClick::new();
        press.set_button(0);
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (list, field, inside) = (Rc::clone(&list), field.clone(), window.clone());
        press.connect_pressed(move |_, _, x, y| {
            let on_field = inside
                .pick(x, y, gtk::PickFlags::DEFAULT)
                .is_some_and(|hit| {
                    hit.is_ancestor(&field) || hit == *field.upcast_ref::<gtk::Widget>()
                });
            if !on_field {
                list.dismiss();
            }
        });
        window.add_controller(press);
    });
}

/// Whether the caret is in `entry`, asked of the window: the focus flags are cleared while the
/// window is not the active one, and the field still has the caret then.
fn holds_focus(entry: &gtk::SearchEntry) -> bool {
    entry
        .root()
        .and_then(|root| root.focus())
        .is_some_and(|focus| focus.is_ancestor(entry))
}

/// Wants the recent searches, and has the model fetch them for the render that shows them.
fn ask(list: &RecentSearches, input: &relm4::Sender<AppInput>) {
    list.want();
    input.emit(AppInput::Search(SearchInput::WantRecent));
}

#[cfg(test)]
#[path = "bar_tests.rs"]
pub(crate) mod tests;
