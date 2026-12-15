//! What the search chrome must say, and what it must never ask the core for twice.

use mailcal_bindings::{SearchDate, SearchForm, SearchHorizon, SearchScope};

use super::{QueryChange, SearchState, date_label, horizon_label, scope_label};

/// A whitespace-only query is not a search; the core reads it as none, and a client that
/// disagreed would draw a horizon line over an ordinary folder.
#[test]
fn only_a_query_with_something_in_it_is_a_search() {
    let mut state = SearchState::default();
    assert!(!state.is_active());

    assert_eq!(state.set_query("   ".to_owned()), None);
    assert!(!state.is_active());

    assert_eq!(
        state.set_query("quarterly".to_owned()),
        Some(QueryChange::Run("quarterly".to_owned()))
    );
    assert!(state.is_active());
}

/// An empty field with no search behind it asks the core for nothing.
///
/// Escape reports an empty field whether or not one is running, and every such report reaching the
/// core as "leave search" would rebuild the snapshot: which resets the list's window, throwing a
/// user who had scrolled a long way down back to the newest mail for a key that changed nothing.
#[test]
fn leaving_a_search_nobody_started_asks_the_core_for_nothing() {
    let mut state = SearchState::default();
    assert_eq!(state.set_query(String::new()), None);

    state.set_query("quarterly".to_owned());
    assert_eq!(state.set_query(String::new()), Some(QueryChange::Leave));
    assert_eq!(state.set_query(String::new()), None);
}

/// A search written into the field (a recent one picked, a form sent) reaches the core once: the
/// field's own debounce then reports the same text, which asks for nothing.
#[test]
fn the_same_text_again_asks_for_nothing() {
    let mut state = SearchState::default();
    assert!(state.set_query("from:dennis".to_owned()).is_some());
    assert_eq!(state.set_query("from:dennis".to_owned()), None);
}

/// The form and the field are filled once per opening and per submission, by a counter a render
/// compares, so a later render does not undo what is typed after.
#[test]
fn each_opening_and_each_fill_is_counted() {
    let mut state = SearchState::default();
    let form = SearchForm {
        from: "dennis".to_owned(),
        ..SearchForm::default()
    };
    state.open_form(form.clone());
    state.open_form(form.clone());
    assert_eq!(state.form(), &(2, form));
    state.fill_field("from:dennis".to_owned());
    assert_eq!(state.fill(), &(1, "from:dennis".to_owned()));
}

#[test]
fn a_forgotten_search_leaves_the_list_on_screen() {
    let mut state = SearchState::default();
    state.set_recent(vec!["invoice".to_owned(), "steffen".to_owned()]);
    state.forget("invoice");
    assert_eq!(state.recent(), ["steffen"]);
}

#[test]
fn every_scope_and_date_has_a_name() {
    assert_eq!(scope_label(SearchScope::CurrentFolder), "Current folder");
    assert_eq!(scope_label(SearchScope::Subfolders), "Subfolders");
    assert_eq!(scope_label(SearchScope::CurrentMailbox), "Current mailbox");
    assert_eq!(scope_label(SearchScope::AllMailboxes), "All mailboxes");
    let dates: Vec<&str> = mailcal_bindings::search_dates()
        .into_iter()
        .map(date_label)
        .collect();
    assert_eq!(
        dates,
        [
            "Any time",
            "Today",
            "Last 7 days",
            "Last 30 days",
            "Last 12 months"
        ]
    );
    assert_eq!(date_label(SearchDate::default()), "Any time");
}

/// Rule 8: the horizon is stated for a search and for nothing else, so the client keys the whole
/// line off the one snapshot field.
#[test]
fn the_horizon_is_stated_only_where_there_was_a_search() {
    assert_eq!(horizon_label(None), None);
    assert_eq!(
        horizon_label(Some(&SearchHorizon::AllTime)),
        Some("Searching all mail".to_owned())
    );
    assert_eq!(
        horizon_label(Some(&SearchHorizon::Months { months: 3 })),
        Some("Searching the last 3 months".to_owned())
    );
}

/// A pressed label's query comes from the core and is shown as already run: the field's own report
/// of that text asks for nothing, and the search goes when the core leaves it.
#[test]
fn a_search_the_core_started_is_shown_and_followed_out() {
    let mut state = SearchState::default();
    let fill = state.fill().0;
    state.follow_core(Some("label:keyword:x".to_owned()));
    assert_eq!(state.query(), "label:keyword:x");
    assert!(state.is_active());
    assert_eq!(state.fill(), &(fill + 1, "label:keyword:x".to_owned()));
    assert!(state.set_query("label:keyword:x".to_owned()).is_none());

    state.follow_core(None);
    assert!(!state.is_active());
    assert_eq!(state.fill().1, "");
}

/// The core may not have run a typed query yet: its silence never clears what was typed.
#[test]
fn a_typed_query_is_not_cleared_by_a_core_that_has_not_run_it() {
    let mut state = SearchState::default();
    state.set_query("invoice".to_owned());
    let fill = state.fill().0;
    state.follow_core(None);
    assert_eq!(state.query(), "invoice");
    assert_eq!(state.fill().0, fill);
}
