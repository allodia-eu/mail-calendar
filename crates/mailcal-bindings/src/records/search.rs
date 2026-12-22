//! Searching mail around the field (`docs/search.md`): the scopes beside it, the recent searches
//! under it, and the form whose fields become the query. Mirrors `mailcal_viewmodel::search` and
//! `search_form`; the value derives are for Linux, which compares and copies these directly.

use mailcal_viewmodel::{
    SearchDate as AppDate, SearchForm as AppForm, SearchScope as AppScope,
    SearchScopeMenu as AppMenu,
};

use crate::MailcalApp;

/// Which folders a search covers, narrowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum SearchScope {
    /// The folder on screen: one folder, the open account's whole mailbox, or (in the unified
    /// view) every account's Inbox.
    CurrentFolder,
    /// The folder on screen and every folder inside it.
    Subfolders,
    /// The open account, without its Trash; every account in the unified view. The default.
    CurrentMailbox,
    /// Every account, without each one's Trash.
    AllMailboxes,
}

/// The scopes to offer beside the search field, and the one in force.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct SearchScopeMenu {
    /// What the person can choose, narrowest first.
    pub offered: Vec<SearchScope>,
    /// The scope in force, one of `offered`.
    pub chosen: SearchScope,
}

/// How recent a message has to be, counted back from today.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Enum)]
pub enum SearchDate {
    /// Any date.
    #[default]
    Any,
    /// Today.
    Today,
    /// Today and the six days before it.
    Last7Days,
    /// Today and the 29 days before it.
    Last30Days,
    /// Since this day a year ago.
    Last12Months,
}

/// The search form's fields. `from` and `to` take people separated by commas or semicolons;
/// `keywords` is anything else, in the query language.
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct SearchForm {
    /// Who sent it: names, parts of names, or addresses.
    pub from: String,
    /// Who it was sent to.
    pub to: String,
    /// Words in the subject; text in double quotes is one phrase.
    pub subject: String,
    /// Free text and any other query terms.
    pub keywords: String,
    /// How recent.
    pub date: SearchDate,
    /// Only messages with files attached.
    pub has_attachment: bool,
}

impl Default for SearchScope {
    fn default() -> Self {
        AppScope::default().into()
    }
}

/// The date presets, in the order a menu lists them.
#[uniffi::export]
pub fn search_dates() -> Vec<SearchDate> {
    AppDate::ALL.into_iter().map(Into::into).collect()
}

#[uniffi::export]
impl MailcalApp {
    /// The recent searches, newest first, for the list under an empty search field. Read from
    /// memory; safe on a UI thread.
    pub fn recent_searches(&self) -> Vec<String> {
        self.app.recent_searches()
    }

    /// The query of the search in force, or `None` when the list is not a search. A search the
    /// core starts (a pressed label) reaches the client only through this: open the search
    /// field showing it, as already run (`docs/search.md`, rule 15). Read from memory; safe on
    /// a UI thread.
    pub fn search_in_force(&self) -> Option<String> {
        self.app.search_in_force()
    }

    /// The query `form` asks for, as it could have been typed. Pure; safe on a UI thread.
    pub fn search_query(&self, form: SearchForm) -> String {
        self.app.search_query(&form.into())
    }

    /// `query` read into the form's fields, to open the form on what is in the field. Pure; safe
    /// on a UI thread.
    pub fn search_form(&self, query: String) -> SearchForm {
        self.app.search_form(&query).into()
    }
}

impl From<SearchScope> for AppScope {
    fn from(scope: SearchScope) -> Self {
        match scope {
            SearchScope::CurrentFolder => Self::CurrentFolder,
            SearchScope::Subfolders => Self::Subfolders,
            SearchScope::CurrentMailbox => Self::CurrentMailbox,
            SearchScope::AllMailboxes => Self::AllMailboxes,
        }
    }
}

impl From<AppScope> for SearchScope {
    fn from(scope: AppScope) -> Self {
        match scope {
            AppScope::CurrentFolder => Self::CurrentFolder,
            AppScope::Subfolders => Self::Subfolders,
            AppScope::CurrentMailbox => Self::CurrentMailbox,
            AppScope::AllMailboxes => Self::AllMailboxes,
        }
    }
}

impl From<AppMenu> for SearchScopeMenu {
    fn from(menu: AppMenu) -> Self {
        Self {
            offered: menu.offered.into_iter().map(Into::into).collect(),
            chosen: menu.chosen.into(),
        }
    }
}

impl From<AppDate> for SearchDate {
    fn from(date: AppDate) -> Self {
        match date {
            AppDate::Any => Self::Any,
            AppDate::Today => Self::Today,
            AppDate::Last7Days => Self::Last7Days,
            AppDate::Last30Days => Self::Last30Days,
            AppDate::Last12Months => Self::Last12Months,
        }
    }
}

impl From<SearchDate> for AppDate {
    fn from(date: SearchDate) -> Self {
        match date {
            SearchDate::Any => Self::Any,
            SearchDate::Today => Self::Today,
            SearchDate::Last7Days => Self::Last7Days,
            SearchDate::Last30Days => Self::Last30Days,
            SearchDate::Last12Months => Self::Last12Months,
        }
    }
}

impl From<SearchForm> for AppForm {
    fn from(form: SearchForm) -> Self {
        Self {
            from: form.from,
            to: form.to,
            subject: form.subject,
            keywords: form.keywords,
            date: form.date.into(),
            has_attachment: form.has_attachment,
        }
    }
}

impl From<AppForm> for SearchForm {
    fn from(form: AppForm) -> Self {
        Self {
            from: form.from,
            to: form.to,
            subject: form.subject,
            keywords: form.keywords,
            date: form.date.into(),
            has_attachment: form.has_attachment,
        }
    }
}
