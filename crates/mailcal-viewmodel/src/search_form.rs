//! The two helpers around the search field ([`docs/search.md`], rules 11 to 14): the searches the
//! person ran recently, and the form whose fields become the query.
//!
//! What a form's fields mean as a query is decided where the query language lives, in the core's
//! `search_form`; this holds the form's shape and the dates its presets stand for.
//!
//! [`docs/search.md`]: https://github.com/allodia-eu/mail-calendar/blob/main/docs/search.md

use engine_core::time::CalendarDate;

/// How many recent searches are kept and offered.
pub const RECENT_SEARCHES: usize = 8;

/// Puts `query` at the top of `recent`, newest first: once, whatever its case, and at most
/// [`RECENT_SEARCHES`] in all. A blank query is not a search. Returns whether `recent` changed.
pub fn remember_search(recent: &mut Vec<String>, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() || recent.first().is_some_and(|newest| newest == query) {
        return false;
    }
    let folded = query.to_lowercase();
    recent.retain(|known| known.to_lowercase() != folded);
    recent.insert(0, query.to_owned());
    recent.truncate(RECENT_SEARCHES);
    true
}

/// Takes `query` off `recent`. Returns whether it was there.
pub fn forget_search(recent: &mut Vec<String>, query: &str) -> bool {
    let before = recent.len();
    recent.retain(|known| known != query);
    recent.len() != before
}

/// The fields of the search form, as the person filled them in.
///
/// `from` and `to` hold one or more people, separated by commas or semicolons, each a name, part
/// of one, or an address. `subject` is words the subject must hold. `keywords` is anything else,
/// in the query language itself: what the form has no field for lands there when a query is
/// read back into it, so nothing typed is lost on the way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchForm {
    /// Who sent it.
    pub from: String,
    /// Who it was sent to.
    pub to: String,
    /// Words in the subject.
    pub subject: String,
    /// Free text and any other query terms.
    pub keywords: String,
    /// How recent.
    pub date: SearchDate,
    /// Only messages with files attached.
    pub has_attachment: bool,
}

/// How recent a message has to be. Each preset is a first day, counted from today in the person's
/// display zone and written into the query as `after:`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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

impl SearchDate {
    /// Every preset, in the order a menu lists them.
    pub const ALL: [Self; 5] = [
        Self::Any,
        Self::Today,
        Self::Last7Days,
        Self::Last30Days,
        Self::Last12Months,
    ];

    /// The first day this preset keeps, or `None` for [`Any`](Self::Any).
    #[must_use]
    pub fn since(self, today: CalendarDate) -> Option<CalendarDate> {
        match self {
            Self::Any => None,
            Self::Today => Some(today),
            Self::Last7Days => today.checked_add_days(-6),
            Self::Last30Days => today.checked_add_days(-29),
            Self::Last12Months => today.checked_months_before(12),
        }
    }

    /// The preset whose first day is `since`, if one is.
    #[must_use]
    pub fn starting(since: CalendarDate, today: CalendarDate) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.since(today) == Some(since))
    }
}

#[cfg(test)]
#[path = "search_form_tests.rs"]
mod tests;
