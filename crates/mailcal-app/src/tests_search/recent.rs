//! Recent searches: what puts a search there, what takes it off, and that it outlives the app
//! (`docs/search.md`, rules 11 and 12).

use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use super::{
    Intent, dated,
    fakes::{FakeProvider, account, app, app_with_prefs, flat_subjects, msg},
};
use crate::ReaderId;

fn work() -> FakeProvider {
    FakeProvider::with(vec![
        dated("m1", "a", "Report on the budget", 1),
        dated("m2", "a", "Lunch", 2),
    ])
}

#[tokio::test]
async fn typing_alone_remembers_nothing() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("work", work())], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::Search(Some("Rep".to_owned()))).await;
    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;

    assert_eq!(app.recent_searches(), Vec::<String>::new());
}

#[tokio::test]
async fn a_submitted_search_runs_and_is_remembered_newest_first() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("work", work())], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SubmitSearch("Lunch".to_owned())).await;
    app.dispatch(Intent::SubmitSearch("Report".to_owned()))
        .await;

    assert_eq!(flat_subjects(&app.mailbox_list()), ["Report on the budget"]);
    assert_eq!(app.recent_searches(), ["Report", "Lunch"]);
}

#[tokio::test]
async fn opening_a_result_remembers_its_search() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("work", work())], &surfaces);
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::Search(Some("Report".to_owned())))
        .await;
    app.dispatch(Intent::OpenMessage {
        reader: ReaderId::Pane,
        message: msg("work", "m1"),
    })
    .await;

    assert_eq!(app.recent_searches(), ["Report"]);
}

#[tokio::test]
async fn a_forgotten_search_is_gone() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(vec![account("work", work())], &surfaces);
    app.dispatch(Intent::SubmitSearch("Lunch".to_owned())).await;
    app.dispatch(Intent::SubmitSearch("Report".to_owned()))
        .await;
    app.dispatch(Intent::ForgetSearch("Lunch".to_owned())).await;

    assert_eq!(app.recent_searches(), ["Report"]);
}

#[tokio::test]
async fn recent_searches_outlive_the_app() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("preferences.toml");
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let first = app_with_prefs(vec![account("work", work())], path.clone(), &surfaces);
    first
        .dispatch(Intent::SubmitSearch("Report".to_owned()))
        .await;
    first.settle_preferences();
    drop(first);

    let second = app_with_prefs(vec![account("work", work())], path, &surfaces);
    assert_eq!(second.recent_searches(), ["Report"]);
}
