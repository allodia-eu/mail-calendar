//! Mail-search actions on the top-level Relm4 model; the half that crosses the core boundary.

use mailcal_bindings::{Intent, SearchForm, SearchScope};

use super::{AppModel, search::QueryChange, settings::Category};

/// What the search chrome asks for.
#[derive(Debug)]
pub(crate) enum SearchInput {
    /// What is in the field, once typing has settled. Empty leaves search, which the core answers
    /// by restoring the account and folder the search was opened from.
    Typed(String),
    /// Enter in the field, or a recent search picked: run it now and remember it.
    Submit(String),
    /// The recent searches are about to show under the field.
    WantRecent,
    /// A recent search's remove button.
    Forget(String),
    /// A scope picked beside the field or in the form.
    Scope(SearchScope),
    /// The search form is opening: fill it from the field.
    OpenForm,
    /// The search form's Search.
    SubmitForm(SearchForm),
}

impl AppModel {
    pub(super) fn search_input(&mut self, input: SearchInput) {
        match input {
            SearchInput::Typed(query) => self.search_mail(query),
            SearchInput::Submit(query) => self.submit_search(query),
            SearchInput::WantRecent => {
                if let Some(app) = &self.app {
                    self.search.set_recent(app.recent_searches());
                }
            }
            SearchInput::Forget(query) => {
                self.search.forget(&query);
                self.dispatch(Intent::ForgetSearch { query });
            }
            SearchInput::Scope(scope) => self.dispatch(Intent::SetSearchScope { scope }),
            SearchInput::OpenForm => {
                if let Some(app) = &self.app {
                    let form = app.search_form(self.search.query().to_owned());
                    self.search.open_form(form);
                }
            }
            SearchInput::SubmitForm(form) => {
                let Some(app) = &self.app else {
                    return;
                };
                let query = app.search_query(form);
                self.search.fill_field(query.clone());
                self.submit_search(query);
            }
        }
    }

    /// Searches for what is in the field, or leaves search when it is empty.
    ///
    /// The query and the scope both live in the **core**, which answers with a mailbox snapshot
    /// like any other list; so there is nothing to project here, and leaving search restores the
    /// account and folder the user opened it from without this client remembering either.
    fn search_mail(&mut self, query: String) {
        let query = match self.search.set_query(query) {
            Some(QueryChange::Run(query)) => Some(query),
            Some(QueryChange::Leave) => None,
            None => return,
        };
        self.dispatch(Intent::Search { query });
    }

    /// Runs `query` now and has the core remember it; a blank one leaves search instead.
    fn submit_search(&mut self, query: String) {
        if query.trim().is_empty() {
            self.search_mail(query);
            return;
        }
        self.search.set_query(query.clone());
        self.dispatch(Intent::SubmitSearch { query });
    }

    /// Opens Settings where the sync depth is, the route the horizon line carries: search finds
    /// only what depth kept, so the fact and the way to change it belong together.
    pub(super) fn open_sync_depth_settings(&mut self) {
        self.settings.open(Some(Category::Accounts));
    }
}
