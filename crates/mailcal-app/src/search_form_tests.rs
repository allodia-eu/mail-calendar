//! The search form and the query it stands for, both ways.

use engine_api::CalendarDate;
use mailcal_viewmodel::{SearchDate, SearchForm};

use super::{form_of, query_of};

fn today() -> CalendarDate {
    "2026-12-13".parse().unwrap()
}

#[test]
fn each_field_becomes_its_operator() {
    let form = SearchForm {
        from: "dennis; Eva Jansen,".to_owned(),
        to: "team@example.org".to_owned(),
        subject: "budget \"q4 plan\"".to_owned(),
        keywords: "invoice".to_owned(),
        date: SearchDate::Last7Days,
        has_attachment: true,
    };
    assert_eq!(
        query_of(&form, today()),
        "invoice subject:budget subject:\"q4 plan\" from:dennis from:\"Eva Jansen\" \
         to:team@example.org after:2026-12-07 has_attachment:true"
    );
}

#[test]
fn an_empty_form_asks_for_nothing() {
    assert_eq!(query_of(&SearchForm::default(), today()), "");
}

#[test]
fn keywords_may_hold_any_query_and_the_form_wins_on_the_date() {
    let form = SearchForm {
        keywords: "cc:boss after:2020-01-01".to_owned(),
        date: SearchDate::Today,
        ..SearchForm::default()
    };
    assert_eq!(query_of(&form, today()), "cc:boss after:2026-12-13");
}

#[test]
fn keywords_that_do_not_parse_are_read_as_words() {
    let form = SearchForm {
        keywords: "half \"open".to_owned(),
        ..SearchForm::default()
    };
    assert_eq!(query_of(&form, today()), "half open");
}

#[test]
fn a_query_reads_back_into_the_fields_it_came_from() {
    let form = SearchForm {
        from: "dennis, Eva Jansen".to_owned(),
        to: "team@example.org".to_owned(),
        subject: "budget \"q4 plan\"".to_owned(),
        keywords: "invoice".to_owned(),
        date: SearchDate::Last30Days,
        has_attachment: true,
    };
    assert_eq!(form_of(&query_of(&form, today()), today()), form);
}

#[test]
fn what_the_form_has_no_field_for_stays_in_the_keywords() {
    let form = form_of(
        "from:dennis cc:boss after:2026-01-01 before:2026-02-01 has_attachment:no",
        today(),
    );
    assert_eq!(form.from, "dennis");
    assert_eq!(form.date, SearchDate::Any);
    assert!(!form.has_attachment);
    assert_eq!(
        form.keywords,
        "cc:boss after:2026-01-01 before:2026-02-01 has_attachment:false"
    );
}

#[test]
fn a_query_that_does_not_parse_lands_in_the_keywords_whole() {
    let form = form_of(" from:\"open ", today());
    assert_eq!(
        form,
        SearchForm {
            keywords: "from:\"open".to_owned(),
            ..SearchForm::default()
        }
    );
}
