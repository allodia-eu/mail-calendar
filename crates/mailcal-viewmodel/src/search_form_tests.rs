//! Recent searches and the form's date presets.

use engine_core::time::CalendarDate;

use super::{RECENT_SEARCHES, SearchDate, forget_search, remember_search};

fn day(text: &str) -> CalendarDate {
    text.parse().unwrap()
}

#[test]
fn a_search_goes_on_top_once_whatever_its_case() {
    let mut recent = vec!["invoice".to_owned(), "Steffen".to_owned()];
    assert!(remember_search(&mut recent, "  steffen "));
    assert_eq!(recent, ["steffen", "invoice"]);
    assert!(!remember_search(&mut recent, "steffen"), "already on top");
    assert!(!remember_search(&mut recent, "   "), "blank is no search");
}

#[test]
fn only_the_newest_are_kept() {
    let mut recent = Vec::new();
    for n in 0..=RECENT_SEARCHES {
        remember_search(&mut recent, &format!("query {n}"));
    }
    assert_eq!(recent.len(), RECENT_SEARCHES);
    assert_eq!(recent[0], format!("query {RECENT_SEARCHES}"));
    assert!(!recent.contains(&"query 0".to_owned()));
}

#[test]
fn a_search_can_be_forgotten() {
    let mut recent = vec!["invoice".to_owned(), "steffen".to_owned()];
    assert!(forget_search(&mut recent, "invoice"));
    assert_eq!(recent, ["steffen"]);
    assert!(!forget_search(&mut recent, "invoice"));
}

#[test]
fn each_preset_counts_back_from_today() {
    let today = day("2026-03-31");
    assert_eq!(SearchDate::Any.since(today), None);
    assert_eq!(SearchDate::Today.since(today), Some(today));
    assert_eq!(SearchDate::Last7Days.since(today), Some(day("2026-03-25")));
    assert_eq!(SearchDate::Last30Days.since(today), Some(day("2026-03-02")));
    assert_eq!(
        SearchDate::Last12Months.since(today),
        Some(day("2025-03-31"))
    );
}

#[test]
fn a_first_day_reads_back_as_its_preset_only_on_the_day_it_was_counted() {
    let today = day("2026-03-31");
    assert_eq!(
        SearchDate::starting(day("2026-03-25"), today),
        Some(SearchDate::Last7Days)
    );
    assert_eq!(SearchDate::starting(day("2026-03-24"), today), None);
    assert_eq!(
        SearchDate::starting(day("2026-03-25"), day("2026-04-01")),
        None,
        "a day later it is a date like any other"
    );
}
