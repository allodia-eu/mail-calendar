//! A folder larger than the load window reports its true count: from the first snapshot, and
//! through a live arrival.

use std::sync::{Arc, Mutex};

use engine_api::AccountId;
use mailcal_viewmodel::ViewMode;

use super::window::{busy_mail, dated};
use crate::{
    Intent, MIN_LOAD_WINDOW,
    tests_fakes::{FakeProvider, account, app, open_folder},
};

#[tokio::test]
async fn a_folder_larger_than_the_load_window_reports_its_true_count_from_the_first_snapshot() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(open_folder("acct-1", "a")).await;

    let first = app.mailbox_list();
    assert_eq!(first.total, MIN_LOAD_WINDOW + 100);
    app.dispatch(Intent::ShowMore).await;
    assert_eq!(app.mailbox_list().total, MIN_LOAD_WINDOW + 100);
}

#[tokio::test]
async fn the_unified_inbox_reports_the_inboxes_true_count_from_the_first_snapshot() {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(Intent::SelectAccount(None)).await;

    assert_eq!(app.mailbox_list().total, MIN_LOAD_WINDOW + 100);
}

/// A 600-message flat folder, open, whose first snapshot has counted it.
async fn large_folder() -> (crate::App<FakeProvider>, AccountId) {
    let surfaces = Arc::new(Mutex::new(Vec::new()));
    let app = app(
        vec![account("acct-1", FakeProvider::with(busy_mail("a")))],
        &surfaces,
    );
    app.dispatch(Intent::RefreshMail).await;
    app.dispatch(Intent::SetViewMode(ViewMode::Flat)).await;
    app.dispatch(open_folder("acct-1", "a")).await;
    assert_eq!(app.mailbox_list().total, MIN_LOAD_WINDOW + 100);
    (app, AccountId::try_from("acct-1").unwrap())
}

#[tokio::test]
async fn a_live_arrival_never_reports_less_than_the_count_the_rebuild_took() {
    let (app, account) = large_folder().await;

    app.apply_live_mail_delta(&account, &[dated("fresh", "a", 7, 0)], &[], 0);

    let total = app.mailbox_list().total;
    assert!(
        (MIN_LOAD_WINDOW + 100..=MIN_LOAD_WINDOW + 101).contains(&total),
        "{total}"
    );
}

#[tokio::test]
async fn a_live_removal_never_drops_the_total_to_the_window() {
    let (app, account) = large_folder().await;
    let gone = engine_api::ProviderKey::new("busy0").unwrap();

    app.apply_live_mail_delta(&account, &[], &[gone], 0);

    let total = app.mailbox_list().total;
    assert!(total >= MIN_LOAD_WINDOW + 99, "{total}");
}

#[tokio::test]
async fn a_search_in_progress_does_not_disturb_the_count() {
    let (app, account) = large_folder().await;
    app.dispatch(Intent::Search(Some("Subject".to_owned())))
        .await;
    app.apply_live_mail_delta(&account, &[dated("fresh", "a", 7, 0)], &[], 0);
    app.dispatch(Intent::Search(None)).await;

    let total = app.mailbox_list().total;
    assert!(
        (MIN_LOAD_WINDOW + 100..=MIN_LOAD_WINDOW + 101).contains(&total),
        "{total}"
    );
}

#[tokio::test]
async fn hidden_rows_do_not_make_a_full_window_read_as_not_full() {
    let (app, account) = large_folder().await;
    let keys: Vec<_> = (0..3)
        .map(|index| engine_api::ProviderKey::new(format!("busy{index}")).unwrap())
        .collect();
    app.hide_rows(&account, &keys).await;

    app.dispatch(open_folder("acct-1", "a")).await;

    assert_eq!(app.mailbox_list().total, MIN_LOAD_WINDOW + 100);
}
