//! The searches the person ran recently (`docs/search.md`, rules 11 and 12): newest first, kept on
//! the device in the preferences file, and never logged.

use engine_api::Provider;
use mailcal_viewmodel::{forget_search, remember_search};

use crate::App;

impl<P: Provider> App<P> {
    /// The query of the search in force, or `None` when the list is not a search. A search the
    /// core starts itself (a pressed label, `docs/search.md` rule 15) reaches a client only
    /// through this: the client opens its field showing it. Held in memory, so this reads no
    /// file.
    #[must_use]
    pub fn search_in_force(&self) -> Option<String> {
        self.search
            .lock()
            .expect("search mutex poisoned")
            .query
            .clone()
    }

    /// The recent searches, newest first: what a client lists under the search field before
    /// anything is typed. Held in memory, so this reads no file.
    #[must_use]
    pub fn recent_searches(&self) -> Vec<String> {
        self.search
            .lock()
            .expect("search mutex poisoned")
            .recent
            .clone()
    }

    /// Remembers `query` as a search the person meant: one they pressed Enter on, picked, sent
    /// from the search form, or opened a result of.
    pub(crate) fn remember_search(&self, query: &str) {
        let mut state = self.search.lock().expect("search mutex poisoned");
        if remember_search(&mut state.recent, query) {
            self.save_recent_searches(state.recent.clone());
        }
    }

    /// Takes `query` off the recent searches.
    pub(crate) fn forget_search(&self, query: &str) {
        let mut state = self.search.lock().expect("search mutex poisoned");
        if forget_search(&mut state.recent, query) {
            self.save_recent_searches(state.recent.clone());
        }
    }

    fn save_recent_searches(&self, recent: Vec<String>) {
        self.prefs
            .edit(move |prefs| prefs.recent_searches.clone_from(&recent));
    }
}
