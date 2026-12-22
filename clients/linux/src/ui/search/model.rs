//! Pure mail-search state for the Linux client: what is typed, the recent searches to offer under
//! the field, the search form's fields, and the sentences the results surface states.
//!
//! The search itself is the **core's**; the query, the scope and its menu, the newest-first order,
//! which searches are recent and what a form's fields mean as a query all live there
//! (`docs/search.md`), and nothing here matches, filters or sorts.

use mailcal_bindings::{SearchDate, SearchForm, SearchHorizon, SearchScope};

use crate::l10n;

/// What a change in the field means for the core.
///
/// Three outcomes rather than two, because "nothing to ask for" is a real one: Escape reports an
/// empty field whether or not a search was running, and leaving one that is not running still
/// costs a full snapshot rebuild; which resets how far down the list the user had scrolled.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum QueryChange {
    /// Run this query.
    Run(String),
    /// Leave search, which resets the scope with it.
    Leave,
}

/// The search chrome's state.
///
/// Deliberately not the results; those arrive in the mailbox snapshot like any other list, so
/// there is no second copy of the rows to fall out of step with the core's. Nor the scope: the
/// snapshot carries the core's menu.
#[derive(Debug, Default)]
pub(crate) struct SearchState {
    query: String,
    /// The recent searches as the core last listed them.
    recent: Vec<String>,
    /// The form's fields as the core read them from the field, counted so a render fills the
    /// form once per opening and leaves what is typed into it alone after.
    form: (u64, SearchForm),
    /// Text for the field, counted the same way: the query a submitted form stands for, the one
    /// moment the field is written by anything but the person typing in it.
    fill: (u64, String),
    /// Whether the field shows a query the core started (a pressed label), not one typed.
    from_core: bool,
}

impl SearchState {
    /// What the field holds.
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Whether a search is running; what the horizon line is revealed by.
    ///
    /// Blank, not empty: the core reads a whitespace-only query as no search at all, so a client
    /// calling that active would draw a horizon line over an ordinary folder.
    pub(crate) fn is_active(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// Records what the field now holds, and answers with what to ask the core for: nothing when
    /// the field says what it said before, as it does once a picked or submitted search has been
    /// written into it and its own debounce reports the same text.
    pub(crate) fn set_query(&mut self, query: String) -> Option<QueryChange> {
        if query == self.query {
            return None;
        }
        let was_active = self.is_active();
        self.from_core = false;
        self.query = query;
        if self.is_active() {
            return Some(QueryChange::Run(self.query.clone()));
        }
        was_active.then_some(QueryChange::Leave)
    }

    pub(crate) fn recent(&self) -> &[String] {
        &self.recent
    }

    pub(crate) fn set_recent(&mut self, recent: Vec<String>) {
        self.recent = recent;
    }

    /// Takes `query` off the list on screen; the core takes it off the stored one.
    pub(crate) fn forget(&mut self, query: &str) {
        self.recent.retain(|known| known != query);
    }

    pub(crate) fn form(&self) -> &(u64, SearchForm) {
        &self.form
    }

    /// The form opens on `form`.
    pub(crate) fn open_form(&mut self, form: SearchForm) {
        self.form = (self.form.0 + 1, form);
    }

    pub(crate) fn fill(&self) -> &(u64, String) {
        &self.fill
    }

    /// Follows the query the core says is in force: one it started (a pressed label) is shown as
    /// already run; when the core has left such a search, the field and the horizon line go too.
    /// A query typed here is never cleared by this, since the core may not have run it yet.
    pub(crate) fn follow_core(&mut self, in_force: Option<String>) {
        match in_force {
            Some(query) if query != self.query => {
                self.query.clone_from(&query);
                self.from_core = true;
                self.fill_field(query);
            }
            None if self.from_core && self.is_active() => {
                self.query.clear();
                self.from_core = false;
                self.fill_field(String::new());
            }
            _ => {}
        }
    }

    /// Writes `text` into the field on the next render.
    pub(crate) fn fill_field(&mut self, text: String) {
        self.fill = (self.fill.0 + 1, text);
    }
}

/// A scope's name, in the scope menu and the form's Search in.
pub(crate) fn scope_label(scope: SearchScope) -> &'static str {
    match scope {
        SearchScope::CurrentFolder => l10n::search_scope_current_folder(),
        SearchScope::Subfolders => l10n::search_scope_subfolders(),
        SearchScope::CurrentMailbox => l10n::search_scope_current_mailbox(),
        SearchScope::AllMailboxes => l10n::search_scope_all_mailboxes(),
    }
}

/// A date preset's name, in the form's Date.
pub(crate) fn date_label(date: SearchDate) -> &'static str {
    match date {
        SearchDate::Any => l10n::search_date_any(),
        SearchDate::Today => l10n::search_date_today(),
        SearchDate::Last7Days => l10n::search_date_last_7_days(),
        SearchDate::Last30Days => l10n::search_date_last_30_days(),
        SearchDate::Last12Months => l10n::search_date_last_12_months(),
    }
}

/// How far back the results reach, or `None` for a list nobody searched.
///
/// The core sends a depth and never words, so the sentence is assembled here like every other
/// string. Saying it is the whole point of the line: search reads this device and nothing else, so
/// an unqualified empty result claims "there is no such message" when it means "not in the last
/// three months": and only the second is something the user can fix.
pub(crate) fn horizon_label(horizon: Option<&SearchHorizon>) -> Option<String> {
    Some(match horizon? {
        SearchHorizon::AllTime => l10n::search_horizon_all().to_owned(),
        SearchHorizon::Months { months } => l10n::search_horizon_months(i64::from(*months)),
    })
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
