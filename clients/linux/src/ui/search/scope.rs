//! The scope menu at the start of the search field (`docs/search.md`, rule 4): the core's scopes,
//! the one in force named on the button and checked in the menu. A pick sends the scope; the next
//! snapshot redraws the mark.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::{gio, glib};
use mailcal_bindings::{SearchScope, SearchScopeMenu};

use super::{
    super::{
        AppInput,
        choice_menu::{self, Choice, ChoiceSection},
        search_actions::SearchInput,
    },
    model::scope_label,
};
use crate::l10n;

pub(super) struct ScopeMenu {
    button: gtk::MenuButton,
    drawn: Rc<RefCell<Option<SearchScopeMenu>>>,
}

impl ScopeMenu {
    pub(super) fn new(sender: &relm4::Sender<AppInput>) -> Self {
        let button = gtk::MenuButton::new();
        button.set_widget_name("search-scope");
        button.set_always_show_arrow(true);
        button.set_tooltip_text(Some(l10n::search_scope_menu()));
        button.set_label(scope_label(SearchScope::CurrentMailbox));
        let action = gio::SimpleAction::new("scope", Some(glib::VariantTy::STRING));
        let input = sender.clone();
        // Every pick is sent, the one already checked too: the unified view checks All mailboxes
        // for the core's default, and picking it there is a choice the core keeps once an account
        // opens. The core ignores a scope already in force.
        action.connect_activate(move |_, target| {
            let token = target.and_then(glib::Variant::str).unwrap_or_default();
            if let Some(scope) = scope_of(token) {
                input.emit(AppInput::Search(SearchInput::Scope(scope)));
            }
        });
        let group = gio::SimpleActionGroup::new();
        group.add_action(&action);
        button.insert_action_group("search", Some(&group));
        Self {
            button,
            drawn: Rc::default(),
        }
    }

    pub(super) fn widget(&self) -> &gtk::MenuButton {
        &self.button
    }

    /// Names the scope in force and checks it, rebuilding the menu only when what is offered moved.
    pub(super) fn render(&self, menu: &SearchScopeMenu) {
        if self.drawn.borrow().as_ref() == Some(menu) {
            return;
        }
        let choices = menu
            .offered
            .iter()
            .map(|&scope| Choice {
                word: scope_label(scope).to_owned(),
                action: "search.scope".to_owned(),
                target: token(scope).to_variant(),
                chosen: scope == menu.chosen,
            })
            .collect();
        choice_menu::set(
            &self.button,
            &[ChoiceSection {
                heading: None,
                choices,
            }],
        );
        self.button.set_label(scope_label(menu.chosen));
        *self.drawn.borrow_mut() = Some(menu.clone());
    }
}

pub(super) fn token(scope: SearchScope) -> &'static str {
    match scope {
        SearchScope::CurrentFolder => "current-folder",
        SearchScope::Subfolders => "subfolders",
        SearchScope::CurrentMailbox => "current-mailbox",
        SearchScope::AllMailboxes => "all-mailboxes",
    }
}

fn scope_of(token: &str) -> Option<SearchScope> {
    [
        SearchScope::CurrentFolder,
        SearchScope::Subfolders,
        SearchScope::CurrentMailbox,
        SearchScope::AllMailboxes,
    ]
    .into_iter()
    .find(|scope| self::token(*scope) == token)
}
