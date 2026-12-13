//! The search form at the end of the search field (`docs/search.md`, rules 13 and 14): Search in,
//! From, To, Subject, Keywords, Date and Has files. It opens on what is in the field, read into its
//! fields by the core, and Search sends the fields back for the core to write as a query.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use gtk::{accessible::Property as AccessibleProperty, glib::SignalHandlerId};
use mailcal_bindings::{SearchDate, SearchForm, SearchScope, SearchScopeMenu, search_dates};

use super::{
    super::{AppInput, icons, search_actions::SearchInput},
    model::{date_label, scope_label},
};
use crate::l10n;

pub(super) struct SearchOptions {
    button: gtk::MenuButton,
    pub(super) scope: gtk::DropDown,
    scope_handler: SignalHandlerId,
    /// The scopes the Search in list was drawn from, in its order.
    scopes: std::rc::Rc<RefCell<Vec<SearchScope>>>,
    pub(super) fields: Fields,
    /// The opening the fields were last filled for.
    filled: Cell<u64>,
}

/// The fields a person fills in.
#[derive(Clone)]
pub(super) struct Fields {
    pub(super) from: gtk::Entry,
    pub(super) to: gtk::Entry,
    pub(super) subject: gtk::Entry,
    pub(super) keywords: gtk::Entry,
    pub(super) date: gtk::DropDown,
    pub(super) has_files: gtk::Switch,
    pub(super) search: gtk::Button,
}

impl Fields {
    fn new() -> Self {
        let entry = |hint: Option<&str>| {
            let entry = gtk::Entry::new();
            entry.set_hexpand(true);
            entry.set_activates_default(true);
            entry.set_placeholder_text(hint);
            entry
        };
        let dates: Vec<&str> = search_dates().into_iter().map(date_label).collect();
        let search = gtk::Button::with_label(l10n::search_form_search());
        search.add_css_class("suggested-action");
        search.set_halign(gtk::Align::End);
        Self {
            from: entry(Some(l10n::search_form_people_hint())),
            to: entry(Some(l10n::search_form_people_hint())),
            subject: entry(None),
            keywords: entry(None),
            date: gtk::DropDown::from_strings(&dates),
            has_files: gtk::Switch::new(),
            search,
        }
    }

    fn fill(&self, form: &SearchForm) {
        self.from.set_text(&form.from);
        self.to.set_text(&form.to);
        self.subject.set_text(&form.subject);
        self.keywords.set_text(&form.keywords);
        let date = search_dates().iter().position(|date| *date == form.date);
        self.date
            .set_selected(date.and_then(|at| u32::try_from(at).ok()).unwrap_or(0));
        self.has_files.set_active(form.has_attachment);
    }

    pub(super) fn read(&self) -> SearchForm {
        let date = usize::try_from(self.date.selected())
            .ok()
            .and_then(|at| search_dates().get(at).copied())
            .unwrap_or(SearchDate::Any);
        SearchForm {
            from: self.from.text().to_string(),
            to: self.to.text().to_string(),
            subject: self.subject.text().to_string(),
            keywords: self.keywords.text().to_string(),
            date,
            has_attachment: self.has_files.is_active(),
        }
    }
}

impl SearchOptions {
    pub(super) fn new(sender: &relm4::Sender<AppInput>) -> Self {
        let fields = Fields::new();
        let scope = gtk::DropDown::from_strings(&[] as &[&str]);
        let scopes: std::rc::Rc<RefCell<Vec<SearchScope>>> = std::rc::Rc::default();
        let (input, drawn) = (sender.clone(), std::rc::Rc::clone(&scopes));
        let scope_handler = scope.connect_selected_notify(move |picker| {
            let picked = usize::try_from(picker.selected())
                .ok()
                .and_then(|at| drawn.borrow().get(at).copied());
            if let Some(scope) = picked {
                input.emit(AppInput::Search(SearchInput::Scope(scope)));
            }
        });

        let grid = gtk::Grid::new();
        grid.set_row_spacing(12);
        grid.set_column_spacing(18);
        grid.set_margin_top(12);
        grid.set_margin_bottom(12);
        grid.set_margin_start(12);
        grid.set_margin_end(12);
        let rows: [(&str, &gtk::Widget); 7] = [
            (l10n::search_scope_menu(), scope.upcast_ref()),
            (l10n::search_form_from(), fields.from.upcast_ref()),
            (l10n::search_form_to(), fields.to.upcast_ref()),
            (l10n::search_form_subject(), fields.subject.upcast_ref()),
            (l10n::search_form_keywords(), fields.keywords.upcast_ref()),
            (l10n::search_form_date(), fields.date.upcast_ref()),
            (l10n::search_form_has_files(), fields.has_files.upcast_ref()),
        ];
        for (at, (name, field)) in (0..).zip(rows) {
            let label = gtk::Label::new(Some(name));
            label.set_xalign(0.0);
            label.add_css_class("heading");
            field.set_halign(if field.is::<gtk::Entry>() {
                gtk::Align::Fill
            } else {
                gtk::Align::Start
            });
            field.update_property(&[AccessibleProperty::Label(name)]);
            grid.attach(&label, 0, at, 1, 1);
            grid.attach(field, 1, at, 1, 1);
        }
        grid.attach(&fields.search, 0, 7, 2, 1);

        let popover = gtk::Popover::new();
        popover.set_child(Some(&grid));
        popover.set_size_request(440, -1);
        popover.set_default_widget(Some(&fields.search));
        let input = sender.clone();
        popover.connect_show(move |_| input.emit(AppInput::Search(SearchInput::OpenForm)));
        let (input, read, shut) = (sender.clone(), fields.clone(), popover.clone());
        fields.search.connect_clicked(move |_| {
            shut.popdown();
            input.emit(AppInput::Search(SearchInput::SubmitForm(read.read())));
        });

        let button = gtk::MenuButton::new();
        button.set_widget_name("search-options");
        button.set_icon_name(icons::SEARCH_OPTIONS);
        button.set_tooltip_text(Some(l10n::search_options()));
        button.update_property(&[AccessibleProperty::Label(l10n::search_options())]);
        button.set_popover(Some(&popover));
        Self {
            button,
            scope,
            scope_handler,
            scopes,
            fields,
            filled: Cell::new(0),
        }
    }

    pub(super) fn widget(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// Fills the fields once per opening, and keeps Search in on the core's scope without sending
    /// it back.
    pub(super) fn render(&self, form: &(u64, SearchForm), menu: &SearchScopeMenu) {
        self.scope.block_signal(&self.scope_handler);
        if *self.scopes.borrow() != menu.offered {
            let names: Vec<&str> = menu.offered.iter().copied().map(scope_label).collect();
            self.scope.set_model(Some(&gtk::StringList::new(&names)));
            self.scopes.borrow_mut().clone_from(&menu.offered);
        }
        if let Some(at) = menu.offered.iter().position(|scope| *scope == menu.chosen) {
            self.scope.set_selected(u32::try_from(at).unwrap_or(0));
        }
        self.scope.unblock_signal(&self.scope_handler);
        if form.0 != self.filled.get() {
            self.fields.fill(&form.1);
            self.filled.set(form.0);
        }
    }
}
