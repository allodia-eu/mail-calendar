//! The open folder is counted after its rows are shown, and the count is kept until the folder's
//! mail changes (`docs/folder-pane.md`, rule 36).

use std::sync::{Arc, Mutex, OnceLock, Weak};

use mailcal_viewmodel::{ListFilter, MailboxListSnapshot, ViewMode};

use super::*;
use crate::{
    MIN_LOAD_WINDOW, MailboxConnector, PAGE,
    folder_counts::{FolderCount, Known},
};

/// Pulls the list on every signal, as a client does, and keeps what it was given.
#[derive(Default)]
struct Client {
    app: OnceLock<Weak<App<WindowProvider>>>,
    lists: Mutex<Vec<MailboxListSnapshot>>,
}

impl AppObserver for Client {
    fn surface_changed(&self, surface: Surface) {
        if surface == Surface::MailboxList
            && let Some(app) = self.app.get().and_then(Weak::upgrade)
        {
            self.lists.lock().unwrap().push(app.mailbox_list());
        }
    }
}

impl Client {
    /// The lists drawn since the last call.
    fn drawn(&self) -> Vec<MailboxListSnapshot> {
        std::mem::take(&mut *self.lists.lock().unwrap())
    }
}

/// An account at three months over `provider`, synced, with the client in front of it.
async fn watched(provider: WindowProvider) -> (Arc<App<WindowProvider>>, Arc<Client>) {
    let client = Arc::new(Client::default());
    let connector: Option<Box<dyn MailboxConnector<WindowProvider>>> = None;
    let app = Arc::new(App::new(
        Engine::open_in_memory().unwrap(),
        vec![account("acct", provider)],
        TimeZoneInit {
            device_zone: TimeZoneId::utc(),
            prefs_path: None,
        },
        connector,
        Arc::clone(&client) as Arc<dyn AppObserver>,
        Telemetry::off(),
    ));
    let _ = client.app.set(Arc::downgrade(&app));
    app.set_account_sync_depth("acct", 3).await;
    app.dispatch(crate::Intent::RefreshMail).await;
    client.drawn();
    (app, client)
}

fn one_recent_message() -> WindowProvider {
    WindowProvider::new(vec![dated_message("recent", "Recent mail", 1)])
}

fn months(list: &MailboxListSnapshot) -> Option<u16> {
    list.more_on_server.as_ref().map(|more| more.months)
}

#[tokio::test]
async fn the_rows_are_shown_before_the_folder_is_counted() {
    let (app, client) = watched(one_recent_message().reporting_total(50)).await;

    open_only_folder(&app, "acct").await;

    let drawn = client.drawn();
    let first = drawn
        .iter()
        .find(|list| list.selected.is_some())
        .expect("the folder was drawn");
    assert_eq!(first.rows.len(), 1, "with its rows");
    assert_eq!(months(first), None, "nothing is claimed before the count");
    assert_eq!(months(drawn.last().unwrap()), Some(3), "the count followed");
}

fn inbox_count(app: &App<WindowProvider>) -> Known<FolderCount> {
    let account = AccountId::try_from("acct").unwrap();
    app.folder_counts
        .folder(&account, &MailboxId::try_from("inbox").unwrap())
}

#[tokio::test]
async fn a_counted_folder_opens_with_its_notice_and_is_drawn_once() {
    let (app, client) = watched(one_recent_message().reporting_total(50)).await;
    open_only_folder(&app, "acct").await;
    assert!(inbox_count(&app).is_current());

    app.dispatch(crate::Intent::SelectAccount(None)).await;
    client.drawn();
    open_only_folder(&app, "acct").await;

    let drawn = client.drawn();
    let opened = drawn.iter().filter(|list| list.selected.is_some());
    let notices: Vec<_> = opened.map(months).collect();
    assert_eq!(notices, [Some(3)]);
}

#[tokio::test]
async fn a_sync_has_the_folder_counted_again_without_taking_the_notice_away() {
    let (app, client) = watched(one_recent_message().reporting_total(50)).await;
    open_only_folder(&app, "acct").await;
    client.drawn();

    app.note_mail_commit(&mail_scope());
    assert!(matches!(inbox_count(&app), Known::Stale(_)));
    app.dispatch(crate::Intent::RefreshMail).await;

    assert!(inbox_count(&app).is_current(), "counted after the sync");
    let drawn = client.drawn();
    assert_eq!(drawn.last().map(months), Some(Some(3)), "it was drawn");
    assert!(drawn.iter().all(|list| months(list) == Some(3)));
}

fn mail_scope() -> SyncScope {
    SyncScope::JmapType {
        account: AccountId::try_from("acct").unwrap(),
        data_type: JmapDataType::Email,
    }
}

/// The unified inbox counts the same folder for its total alone, without the server's side.
#[tokio::test]
async fn a_folder_first_counted_for_a_total_keeps_its_notice_through_a_sync() {
    let (app, client) = watched(six_hundred().reporting_total(900)).await;
    app.dispatch(crate::Intent::SetViewMode(ViewMode::Flat))
        .await;
    assert!(inbox_count(&app).is_current(), "counted for the total");
    open_only_folder(&app, "acct").await;
    client.drawn();

    app.note_mail_commit(&mail_scope());
    app.rebuild_snapshot().await;

    let notices: Vec<_> = client.drawn().iter().map(months).collect();
    assert_eq!(notices, [Some(3)]);
}

#[tokio::test]
async fn a_folder_the_server_reports_no_count_for_is_not_counted() {
    let (app, _client) = watched(one_recent_message()).await;
    open_only_folder(&app, "acct").await;
    assert_eq!(inbox_count(&app), Known::Unknown);
}

#[tokio::test]
async fn clearing_the_mail_forgets_the_count() {
    let (app, _client) = watched(one_recent_message().reporting_total(50)).await;
    open_only_folder(&app, "acct").await;
    app.folder_counts.mail_cleared(None);
    assert_eq!(inbox_count(&app), Known::Unknown);
}

/// Six hundred messages: more than one load reads.
fn six_hundred() -> WindowProvider {
    WindowProvider::new(
        (0..600)
            .map(|index| dated_message(&format!("m{index:03}"), "Recent mail", 1))
            .collect(),
    )
}

#[tokio::test]
async fn a_flat_list_is_drawn_with_more_to_come_and_then_with_its_count() {
    let (app, client) = watched(six_hundred()).await;

    app.dispatch(crate::Intent::SetViewMode(ViewMode::Flat))
        .await;

    let drawn = client.drawn();
    assert!(drawn.iter().all(|list| list.rows.len() == PAGE));
    let totals: Vec<_> = drawn.iter().map(|list| list.total).collect();
    assert_eq!(totals, [MIN_LOAD_WINDOW, 600]);

    // The folder is the unified inbox's one mailbox, counted already.
    open_only_folder(&app, "acct").await;
    let opened = client.drawn();
    let folder = opened.iter().find(|list| list.selected.is_some());
    assert_eq!(folder.expect("the folder was drawn").total, 600);
}

#[tokio::test]
async fn a_filtered_list_is_drawn_and_then_counted_by_its_filter() {
    let (app, client) = watched(six_hundred()).await;
    app.dispatch(crate::Intent::SetViewMode(ViewMode::Flat))
        .await;
    open_only_folder(&app, "acct").await;
    client.drawn();

    app.dispatch(crate::Intent::SetListFilter(Some(ListFilter::Unread)))
        .await;

    let totals: Vec<_> = client.drawn().iter().map(|list| list.total).collect();
    assert_eq!(totals, [MIN_LOAD_WINDOW, 600]);
}
