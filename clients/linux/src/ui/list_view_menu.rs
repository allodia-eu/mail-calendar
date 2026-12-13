//! The list header's filter and sort controls (`docs/list-view.md`): the menu the core decides,
//! and the filter in force as a chip that clears it in one press.
//!
//! Nothing is decided here. Each item of the core's menu carries what choosing it asks for, so a
//! pick sends that and the next snapshot redraws the marks.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, gio, glib};
use mailcal_bindings::{
    Intent, ListDirectionLabel, ListFilter, ListSort, ListSortDirection, ListSortKey, ListViewMenu,
    MailboxListSnapshot,
};

use super::{AppInput, icons};
use crate::l10n;

/// A change to the list's sort or filter, as the menu or the chip asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListViewChange {
    Sort(ListSort),
    Filter(Option<ListFilter>),
}

impl ListViewChange {
    pub(crate) fn intent(self) -> Intent {
        match self {
            Self::Sort(sort) => Intent::SetListSort { sort },
            Self::Filter(filter) => Intent::SetListFilter { filter },
        }
    }
}

/// The chip and the menu button, packed at the end of the list header.
pub(super) struct ListViewControls {
    root: gtk::Box,
    chip: gtk::Button,
    chip_icon: gtk::Image,
    chip_label: gtk::Label,
    button: gtk::MenuButton,
    filter: gio::SimpleAction,
    sort_key: gio::SimpleAction,
    direction: gio::SimpleAction,
    /// The menu drawn last, which the actions read a pick against.
    drawn: Rc<RefCell<Option<ListViewMenu>>>,
}

impl ListViewControls {
    pub(super) fn new(sender: &relm4::Sender<AppInput>) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let (chip, chip_icon, chip_label) = chip(sender);
        let button = gtk::MenuButton::new();
        button.set_icon_name(icons::LIST_VIEW);
        button.set_tooltip_text(Some(l10n::list_view_menu()));
        button.update_property(&[AccessibleProperty::Label(l10n::list_view_menu())]);
        root.append(&chip);
        root.append(&button);
        root.set_visible(false);

        let drawn: Rc<RefCell<Option<ListViewMenu>>> = Rc::default();
        let stateful = |name: &str| {
            gio::SimpleAction::new_stateful(
                name,
                Some(glib::VariantTy::STRING),
                &String::new().to_variant(),
            )
        };
        let (filter, sort_key, direction) = (
            stateful("filter"),
            stateful("sort-key"),
            stateful("direction"),
        );
        let group = gio::SimpleActionGroup::new();
        for (action, pick) in [
            (&filter, pick_filter as Pick),
            (&sort_key, pick_sort_key),
            (&direction, pick_direction),
        ] {
            let (menu, input) = (Rc::clone(&drawn), sender.clone());
            action.connect_activate(move |_, target| {
                let token = target.and_then(glib::Variant::str).unwrap_or_default();
                if let Some(change) = menu.borrow().as_ref().and_then(|menu| pick(menu, token)) {
                    input.emit(AppInput::SetListView(change));
                }
            });
            group.add_action(action);
        }
        button.insert_action_group("list", Some(&group));
        Self {
            root,
            chip,
            chip_icon,
            chip_label,
            button,
            filter,
            sort_key,
            direction,
            drawn,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Shows the controls the snapshot's list offers, marked as it stands.
    pub(super) fn render(&self, snapshot: &MailboxListSnapshot) {
        let Some(menu) = snapshot.list_menu.as_ref() else {
            self.root.set_visible(false);
            return;
        };
        self.root.set_visible(true);
        match snapshot.list_view.filter {
            Some(filter) => {
                self.chip_icon.set_icon_name(Some(filter_icon(filter)));
                self.chip_label.set_label(filter_label(filter));
                self.chip
                    .update_property(&[AccessibleProperty::Label(filter_label(filter))]);
                self.chip.set_visible(true);
            }
            None => self.chip.set_visible(false),
        }
        if self.drawn.borrow().as_ref() == Some(menu) {
            return;
        }
        self.button.set_menu_model(Some(&model(menu)));
        let checked_filter = menu.filters.iter().find(|item| item.checked);
        self.filter.set_state(
            &checked_filter
                .map_or("", |item| filter_token(item.filter))
                .to_variant(),
        );
        let checked_key = menu.sort_keys.iter().find(|item| item.checked);
        self.sort_key.set_state(
            &checked_key
                .map_or("", |item| key_token(item.key))
                .to_variant(),
        );
        let checked_direction = menu.directions.iter().find(|item| item.checked);
        self.direction.set_state(
            &checked_direction
                .map_or("", |item| direction_token(item.choose.direction))
                .to_variant(),
        );
        *self.drawn.borrow_mut() = Some(menu.clone());
    }
}

type Pick = fn(&ListViewMenu, &str) -> Option<ListViewChange>;

fn pick_filter(menu: &ListViewMenu, token: &str) -> Option<ListViewChange> {
    menu.filters
        .iter()
        .find(|item| filter_token(item.filter) == token)
        .map(|item| ListViewChange::Filter(item.choose))
}

fn pick_sort_key(menu: &ListViewMenu, token: &str) -> Option<ListViewChange> {
    menu.sort_keys
        .iter()
        .find(|item| key_token(item.key) == token)
        .map(|item| ListViewChange::Sort(item.choose))
}

fn pick_direction(menu: &ListViewMenu, token: &str) -> Option<ListViewChange> {
    menu.directions
        .iter()
        .find(|item| direction_token(item.choose.direction) == token)
        .map(|item| ListViewChange::Sort(item.choose))
}

/// The chip that shows the filter in force; pressing it shows all the mail again.
fn chip(sender: &relm4::Sender<AppInput>) -> (gtk::Button, gtk::Image, gtk::Label) {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = gtk::Image::new();
    let label = gtk::Label::new(None);
    content.append(&icon);
    content.append(&label);
    content.append(&gtk::Image::from_icon_name(icons::CLEAR_FILTER));
    let button = gtk::Button::new();
    button.set_child(Some(&content));
    button.add_css_class("mailcal-filter-chip");
    button.set_tooltip_text(Some(l10n::list_filter_clear()));
    button.set_visible(false);
    let input = sender.clone();
    button.connect_clicked(move |_| {
        input.emit(AppInput::SetListView(ListViewChange::Filter(None)));
    });
    (button, icon, label)
}

/// The menu: the filters, the sort keys, then the two directions of the chosen key.
fn model(menu: &ListViewMenu) -> gio::Menu {
    let section = |items: Vec<(&str, &str, String)>| {
        let section = gio::Menu::new();
        for (label, action, token) in items {
            let item = gio::MenuItem::new(Some(label), None);
            item.set_action_and_target_value(Some(action), Some(&token.to_variant()));
            section.append_item(&item);
        }
        section
    };
    let filters = section(
        menu.filters
            .iter()
            .map(|item| {
                let token = filter_token(item.filter).to_owned();
                (filter_label(item.filter), "list.filter", token)
            })
            .collect(),
    );
    let keys = section(
        menu.sort_keys
            .iter()
            .map(|item| {
                (
                    key_label(item.key),
                    "list.sort-key",
                    key_token(item.key).to_owned(),
                )
            })
            .collect(),
    );
    let directions = section(
        menu.directions
            .iter()
            .map(|item| {
                let token = direction_token(item.choose.direction).to_owned();
                (direction_label(item.label), "list.direction", token)
            })
            .collect(),
    );
    let model = gio::Menu::new();
    model.append_section(Some(l10n::list_view_filter_by()), &filters);
    model.append_section(Some(l10n::list_view_sort_by()), &keys);
    model.append_section(None, &directions);
    model
}

fn filter_token(filter: ListFilter) -> &'static str {
    match filter {
        ListFilter::Unread => "unread",
        ListFilter::Flagged => "flagged",
        ListFilter::ToMe => "to-me",
        ListFilter::HasFiles => "has-files",
    }
}

fn key_token(key: ListSortKey) -> &'static str {
    match key {
        ListSortKey::Date => "date",
        ListSortKey::From => "from",
        ListSortKey::Subject => "subject",
        ListSortKey::Size => "size",
        ListSortKey::Importance => "importance",
        ListSortKey::Flag => "flag",
    }
}

fn direction_token(direction: ListSortDirection) -> &'static str {
    match direction {
        ListSortDirection::Ascending => "ascending",
        ListSortDirection::Descending => "descending",
    }
}

pub(super) fn filter_label(filter: ListFilter) -> &'static str {
    match filter {
        ListFilter::Unread => l10n::list_filter_unread(),
        ListFilter::Flagged => l10n::list_filter_flagged(),
        ListFilter::ToMe => l10n::list_filter_to_me(),
        ListFilter::HasFiles => l10n::list_filter_has_files(),
    }
}

pub(super) fn filter_icon(filter: ListFilter) -> &'static str {
    match filter {
        ListFilter::Unread => icons::FILTER_UNREAD,
        ListFilter::Flagged => icons::FILTER_FLAGGED,
        ListFilter::ToMe => icons::FILTER_TO_ME,
        ListFilter::HasFiles => icons::FILTER_HAS_FILES,
    }
}

fn key_label(key: ListSortKey) -> &'static str {
    match key {
        ListSortKey::Date => l10n::list_sort_date(),
        ListSortKey::From => l10n::list_sort_from(),
        ListSortKey::Subject => l10n::list_sort_subject(),
        ListSortKey::Size => l10n::list_sort_size(),
        ListSortKey::Importance => l10n::list_sort_importance(),
        ListSortKey::Flag => l10n::list_sort_flag(),
    }
}

fn direction_label(label: ListDirectionLabel) -> &'static str {
    match label {
        ListDirectionLabel::OldestOnTop => l10n::list_order_oldest_on_top(),
        ListDirectionLabel::NewestOnTop => l10n::list_order_newest_on_top(),
        ListDirectionLabel::AOnTop => l10n::list_order_a_on_top(),
        ListDirectionLabel::ZOnTop => l10n::list_order_z_on_top(),
        ListDirectionLabel::SmallestOnTop => l10n::list_order_smallest_on_top(),
        ListDirectionLabel::LargestOnTop => l10n::list_order_largest_on_top(),
        ListDirectionLabel::LowOnTop => l10n::list_order_low_on_top(),
        ListDirectionLabel::HighOnTop => l10n::list_order_high_on_top(),
        ListDirectionLabel::UnflaggedOnTop => l10n::list_order_unflagged_on_top(),
        ListDirectionLabel::FlaggedOnTop => l10n::list_order_flagged_on_top(),
    }
}

#[cfg(test)]
#[path = "list_view_menu_tests.rs"]
mod tests;
