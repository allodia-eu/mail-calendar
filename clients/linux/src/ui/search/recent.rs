//! The recent searches under an empty search field (`docs/search.md`, rule 11): picked with the
//! pointer, or with Up, Down and Enter while the caret stays in the field, and each one removable.
//!
//! The list is the core's; this draws it. The popover never takes the focus: typing goes on into
//! the field, and the first character typed puts the list away.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use adw::prelude::*;
use gtk::accessible::Property as AccessibleProperty;

use super::super::{AppInput, icons, search_actions::SearchInput};
use crate::l10n;

pub(super) struct RecentSearches {
    popover: gtk::Popover,
    list: gtk::ListBox,
    /// The searches the rows were drawn from, in row order.
    drawn: Rc<RefCell<Vec<String>>>,
    /// Whether the person has asked for the list: the field focused or pressed while empty, and
    /// not left or typed in since.
    wanted: Cell<bool>,
}

impl RecentSearches {
    pub(super) fn new(entry: &gtk::SearchEntry, sender: &relm4::Sender<AppInput>) -> Rc<Self> {
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        list.set_focusable(false);
        list.add_css_class("navigation-sidebar");
        list.update_property(&[AccessibleProperty::Label(l10n::search_placeholder())]);
        let popover = gtk::Popover::new();
        popover.set_child(Some(&list));
        popover.set_parent(entry);
        popover.set_autohide(false);
        popover.set_has_arrow(false);
        popover.set_position(gtk::PositionType::Bottom);
        popover.set_halign(gtk::Align::Start);
        let recent = Rc::new(Self {
            popover,
            list,
            drawn: Rc::default(),
            wanted: Cell::new(false),
        });
        let (input, field) = (sender.clone(), entry.clone());
        let weak = Rc::downgrade(&recent);
        recent.list.connect_row_activated(move |_, row| {
            if let Some(recent) = weak.upgrade() {
                recent.pick(row.index(), &field, &input);
            }
        });
        recent
    }

    /// Asks for the list; it shows on the render that brings it, if there is one to show.
    pub(super) fn want(&self) {
        self.wanted.set(true);
    }

    /// Puts the list away until it is asked for again.
    pub(super) fn dismiss(&self) {
        self.wanted.set(false);
        self.popover.popdown();
    }

    #[cfg(test)]
    pub(super) fn rows(&self) -> &gtk::ListBox {
        &self.list
    }

    pub(super) fn is_shown(&self) -> bool {
        self.popover.is_visible()
    }

    /// Draws `recent` and shows it while it is wanted, there is something in it, and the field is
    /// empty.
    pub(super) fn render(
        &self,
        recent: &[String],
        entry: &gtk::SearchEntry,
        sender: &relm4::Sender<AppInput>,
    ) {
        if self.drawn.borrow().as_slice() != recent {
            self.list.remove_all();
            for query in recent {
                self.list.append(&row(query, sender));
            }
            *self.drawn.borrow_mut() = recent.to_vec();
            // A popover on screen keeps the size it opened at; laid out again, it fits its rows.
            if self.popover.is_visible() {
                self.popover.present();
            }
        }
        if self.wanted.get() && !recent.is_empty() && entry.text().is_empty() {
            self.popover.set_size_request(entry.width().max(320), -1);
            self.popover.popup();
        } else {
            self.popover.popdown();
        }
    }

    /// Moves the highlight one row down (`1`) or up (`-1`), stopping at either end.
    pub(super) fn step(&self, by: i32) {
        let Some(last) = self.drawn.borrow().len().checked_sub(1) else {
            return;
        };
        let last = i32::try_from(last).unwrap_or(i32::MAX);
        let next = self
            .list
            .selected_row()
            .map_or(if by > 0 { 0 } else { last }, |row| {
                (row.index() + by).clamp(0, last)
            });
        if let Some(row) = self.list.row_at_index(next) {
            self.list.select_row(Some(&row));
        }
    }

    /// Picks the highlighted row, if one is. Returns whether one was.
    pub(super) fn pick_highlighted(
        &self,
        entry: &gtk::SearchEntry,
        sender: &relm4::Sender<AppInput>,
    ) -> bool {
        let Some(row) = self.list.selected_row() else {
            return false;
        };
        self.pick(row.index(), entry, sender);
        true
    }

    /// Writes the search at `index` into the field and runs it.
    fn pick(&self, index: i32, entry: &gtk::SearchEntry, sender: &relm4::Sender<AppInput>) {
        let Some(query) = usize::try_from(index)
            .ok()
            .and_then(|index| self.drawn.borrow().get(index).cloned())
        else {
            return;
        };
        self.dismiss();
        entry.set_text(&query);
        entry.set_position(-1);
        sender.emit(AppInput::Search(SearchInput::Submit(query)));
    }
}

impl Drop for RecentSearches {
    fn drop(&mut self) {
        self.popover.unparent();
    }
}

/// One recent search: the clock, the words, and the button that removes it.
fn row(query: &str, sender: &relm4::Sender<AppInput>) -> gtk::ListBoxRow {
    let label = gtk::Label::new(Some(query));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let forget = gtk::Button::from_icon_name(icons::CLOSE);
    forget.add_css_class("flat");
    forget.add_css_class("circular");
    forget.set_focus_on_click(false);
    forget.set_tooltip_text(Some(l10n::search_recent_forget()));
    forget.update_property(&[AccessibleProperty::Label(l10n::search_recent_forget())]);
    let (input, owned) = (sender.clone(), query.to_owned());
    forget.connect_clicked(move |_| {
        input.emit(AppInput::Search(SearchInput::Forget(owned.clone())));
    });
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.append(&gtk::Image::from_icon_name(icons::RECENT_SEARCH));
    content.append(&label);
    content.append(&forget);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&content));
    row.set_focusable(false);
    row.update_property(&[AccessibleProperty::Label(query)]);
    row
}
