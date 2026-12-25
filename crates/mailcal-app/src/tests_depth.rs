//! Sync-depth lifecycle tests: new-account defaults, widening/narrowing, and account deletion.

use engine_api::{AccountId, CalendarWrites, EmailAddress, Engine, TimeZoneId};
use engine_core::{
    ids::{MailboxId, MessageId},
    mail::{Mailbox, MailboxRole, Message},
    membership::Memberships,
    sync::{JmapDataType, MailboxWindows, SyncScope, SyncState, SyncUpdate},
    time::UtcDateTime,
};
use engine_provider::{
    Capabilities, ConnectionInfo, EmailChunk, EmailStream, Provider, ProviderResult, ScopeSync,
};
use futures::StreamExt as _;
use mailcal_account::SyncDepth;
use mailcal_viewmodel::EmptyReason;

use super::{Account, App, AppObserver, Surface, Telemetry, TimeZoneInit};

struct SilentObserver;

impl AppObserver for SilentObserver {
    fn surface_changed(&self, _surface: Surface) {}
}

#[derive(Clone)]
struct WindowProvider {
    messages: Vec<Message>,
    caps: Capabilities,
    /// Whether the mail download fails, as on a server that cannot be reached.
    fails: bool,
    /// The unread count the server reports for the Inbox, when it reports one.
    server_unread: Option<u32>,
    server_total: Option<u32>,
    /// A sync that waits here when armed: reading the folder list, or holding the mail scope.
    hold: std::sync::Arc<Hold>,
}

/// Holds the next sync of a [`WindowProvider`] until released.
#[derive(Default)]
struct Hold {
    armed: std::sync::atomic::AtomicBool,
    armed_at_folders: std::sync::atomic::AtomicBool,
    started: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl Hold {
    async fn wait_if(&self, armed: &std::sync::atomic::AtomicBool) {
        if armed.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.started.notify_one();
            self.release.notified().await;
        }
    }
}

impl WindowProvider {
    fn new(messages: Vec<Message>) -> Self {
        Self {
            messages,
            caps: Capabilities::none().with_mail(),
            fails: false,
            server_unread: None,
            server_total: None,
            hold: std::sync::Arc::default(),
        }
    }

    fn reporting_unread(self, unread: u32) -> Self {
        Self {
            server_unread: Some(unread),
            ..self
        }
    }

    fn reporting_total(self, total: u32) -> Self {
        Self {
            server_total: Some(total),
            ..self
        }
    }

    fn failing() -> Self {
        Self {
            fails: true,
            ..Self::new(Vec::new())
        }
    }
}

#[async_trait::async_trait]
impl Provider for WindowProvider {
    fn connection_info(&self) -> ConnectionInfo {
        ConnectionInfo::new(self.caps)
    }

    fn mailbox_scope(&self, account: &AccountId) -> SyncScope {
        SyncScope::JmapType {
            account: account.clone(),
            data_type: JmapDataType::Mailbox,
        }
    }

    fn email_scope(&self, account: &AccountId) -> SyncScope {
        SyncScope::JmapType {
            account: account.clone(),
            data_type: JmapDataType::Email,
        }
    }

    async fn sync_mailboxes(
        &self,
        _account: &AccountId,
        cursor: Option<&SyncState>,
    ) -> ProviderResult<ScopeSync<Mailbox>> {
        self.hold.wait_if(&self.hold.armed_at_folders).await;
        if cursor.is_some() {
            return Ok(ScopeSync::new(
                SyncUpdate::delta(Vec::new(), Vec::new()),
                SyncState::new("mbox-2"),
            ));
        }
        let mut inbox = Mailbox::new(MailboxId::try_from("inbox").unwrap(), "Inbox");
        inbox.role = Some(MailboxRole::Inbox);
        inbox.unread_count = self.server_unread;
        inbox.total_count = self.server_total;
        let present = [inbox.id.key().clone()].into();
        Ok(ScopeSync::new(
            SyncUpdate::snapshot(vec![inbox], present),
            SyncState::new("mbox-1"),
        ))
    }

    fn stream_email<'a>(
        &'a self,
        _account: &AccountId,
        cursor: Option<&'a SyncState>,
        window: MailboxWindows,
        _fetch_batch: usize,
        _chunk_size: usize,
    ) -> EmailStream<'a> {
        let hold = std::sync::Arc::clone(&self.hold);
        let inner = self.stream_email_now(cursor, &window);
        Box::pin(
            futures::stream::once(async move {
                hold.wait_if(&hold.armed).await;
                inner
            })
            .flatten(),
        )
    }
}

impl WindowProvider {
    fn stream_email_now<'a>(
        &'a self,
        cursor: Option<&'a SyncState>,
        window: &MailboxWindows,
    ) -> EmailStream<'a> {
        if self.fails {
            return Box::pin(futures::stream::iter(vec![Err(
                engine_provider::ProviderError::retryable("server unreachable"),
            )]));
        }
        if cursor.is_some() {
            return Box::pin(futures::stream::iter(vec![Ok(EmailChunk::additive(
                Vec::new(),
                Vec::new(),
                None,
                SyncState::new("email-2"),
            ))]));
        }
        let messages: Vec<Message> = self
            .messages
            .iter()
            .filter(|message| window.admits(message.mailboxes.iter(), message.received_at))
            .cloned()
            .collect();
        let present = messages.iter().map(|m| m.id.key().clone()).collect();
        Box::pin(futures::stream::iter(vec![Ok(EmailChunk::reconcile_last(
            messages,
            present,
            None,
            SyncState::new("email-1"),
        ))]))
    }
}

impl engine_api::MailboxWrites for WindowProvider {}
impl engine_api::CalendarSync for WindowProvider {}
impl CalendarWrites for WindowProvider {}

/// What a new account should start at on the target running the suite.
fn expected_default_depth() -> u16 {
    crate::form_factor::FormFactor::current().default_sync_depth_months()
}

/// The fixture keys that fall inside that default: the fixture is 1, 4 and 7 months old, so a
/// three-month default admits only the first and a six-month one the first two. "Old" is
/// outside either, which is the part that makes these assertions mean something on any target.
fn expected_default_keys() -> Vec<&'static str> {
    if expected_default_depth() >= 4 {
        vec!["middle", "recent"]
    } else {
        vec!["recent"]
    }
}

#[tokio::test]
async fn adding_a_new_account_takes_its_platform_default_and_syncs_only_that_window() {
    let app = test_app(Vec::new());

    app.add_account(account("acct", window_provider())).await;

    // The depth itself is the form factor's to decide (and is asserted there for both values);
    // what matters here is that a new account *takes* it, and syncs no wider than it.
    assert_eq!(account_depth(&app, "acct").await, expected_default_depth());
    assert_eq!(stored_keys(&app, "acct").await, expected_default_keys());
}

#[tokio::test]
async fn widening_sync_depth_clears_cursors_and_backfills_the_new_window() {
    let app = test_app(vec![account("acct", window_provider())]);
    app.dispatch(super::Intent::RefreshMail).await;
    assert_eq!(stored_keys(&app, "acct").await, vec!["recent"]);

    app.update_account_sync_depth("acct", 6).await;

    assert_eq!(account_depth(&app, "acct").await, 6);
    assert_eq!(stored_keys(&app, "acct").await, vec!["middle", "recent"]);
}

#[tokio::test]
async fn narrowing_sync_depth_clears_cursors_and_removes_out_of_window_mail() {
    let app = test_app(vec![account("acct", window_provider())]);
    app.set_account_sync_depth("acct", 6).await;
    app.dispatch(super::Intent::RefreshMail).await;
    assert_eq!(stored_keys(&app, "acct").await, vec!["middle", "recent"]);

    app.update_account_sync_depth("acct", 3).await;

    assert_eq!(account_depth(&app, "acct").await, 3);
    assert_eq!(stored_keys(&app, "acct").await, vec!["recent"]);
}

#[tokio::test]
async fn narrowing_sync_depth_removes_out_of_window_mail_with_the_network_down() {
    // Depth is what the user gets to say about how much mail is on *their device*, so it
    // must hold without a server. The re-snapshot reaches the same state when it can; if
    // it were the only path, "keep three months" would mean nothing until connectivity
    // returned, and the space would not come back at all.
    let app = test_app(vec![account("acct", window_provider())]);
    app.set_account_sync_depth("acct", 6).await;
    app.dispatch(super::Intent::RefreshMail).await;
    assert_eq!(stored_keys(&app, "acct").await, vec!["middle", "recent"]);
    app.dispatch(super::Intent::ReportNetworkReachable(false))
        .await;

    app.update_account_sync_depth("acct", 3).await;

    assert_eq!(stored_keys(&app, "acct").await, vec!["recent"]);
}

#[tokio::test]
async fn widening_sync_depth_with_the_network_down_keeps_the_mail_it_has() {
    // The prune runs only on a narrowing. A widen offline can fetch nothing, but it must
    // not mistake "I could not reach the wider window" for "drop what I already hold".
    let app = test_app(vec![account("acct", window_provider())]);
    app.dispatch(super::Intent::RefreshMail).await;
    app.dispatch(super::Intent::ReportNetworkReachable(false))
        .await;

    app.update_account_sync_depth("acct", 6).await;

    assert_eq!(account_depth(&app, "acct").await, 6);
    assert_eq!(stored_keys(&app, "acct").await, vec!["recent"]);
}

#[tokio::test]
async fn removing_an_account_forgets_engine_data_and_sync_settings() {
    let app = test_app(vec![account("acct", window_provider())]);
    app.set_account_sync_depth("acct", 6).await;
    app.dispatch(super::Intent::RefreshMail).await;
    assert_eq!(stored_keys(&app, "acct").await, vec!["middle", "recent"]);

    app.remove_account(&AccountId::try_from("acct").unwrap())
        .await;

    assert_eq!(stored_keys(&app, "acct").await, [] as [String; 0]);
    app.add_account(account("acct", window_provider())).await;
    assert_eq!(account_depth(&app, "acct").await, expected_default_depth());
    assert_eq!(stored_keys(&app, "acct").await, expected_default_keys());
}

#[tokio::test]
async fn an_empty_folder_under_a_bounded_depth_says_the_server_may_hold_more() {
    // Every message this folder holds is older than the depth, so the list is empty while the
    // folder is not: the shape a years-old archive folder takes, and the one the unread badge
    // beside it contradicts (`docs/folder-pane.md`, rule 5).
    let archive = WindowProvider::new(vec![dated_message("old", "Old mail", 7)]);
    let app = test_app(vec![account("acct", archive)]);
    app.set_account_sync_depth("acct", 3).await;
    app.dispatch(super::Intent::RefreshMail).await;
    open_only_folder(&app, "acct").await;

    let snapshot = app.mailbox_list();

    assert_eq!(snapshot.total, 0, "nothing in the window to list");
    assert_eq!(
        snapshot.empty_reason,
        Some(EmptyReason::OutsideSyncDepth(3)),
        "an empty list under a bounded depth must offer the setting that would fill it",
    );
}

#[tokio::test]
async fn an_empty_folder_at_all_time_depth_says_the_folder_is_empty() {
    // Nothing was held back, so the folder really is empty and there is no setting to offer.
    let app = test_app(vec![account("empty", WindowProvider::new(Vec::new()))]);
    app.set_account_sync_depth("empty", 0).await;
    app.dispatch(super::Intent::RefreshMail).await;
    open_only_folder(&app, "empty").await;

    let snapshot = app.mailbox_list();

    assert_eq!(snapshot.total, 0);
    assert_eq!(snapshot.empty_reason, Some(EmptyReason::NoMail));
}

#[tokio::test]
async fn a_list_with_rows_gives_no_empty_reason() {
    let app = test_app(vec![account("acct", window_provider())]);
    app.set_account_sync_depth("acct", 6).await;
    app.dispatch(super::Intent::RefreshMail).await;
    open_only_folder(&app, "acct").await;

    let snapshot = app.mailbox_list();

    assert!(snapshot.total > 0, "the six-month window holds mail");
    assert_eq!(
        snapshot.empty_reason, None,
        "a list that has rows explains nothing",
    );
}

/// Selects the account and its only folder, which is what puts a single folder's mail on
/// screen; the unified view answers for every account at once and is not what these assert on.
async fn open_only_folder(app: &App<WindowProvider>, account: &str) {
    app.dispatch(super::Intent::SelectAccount(Some(account.to_owned())))
        .await;
    app.dispatch(super::Intent::SelectFolder {
        folder: super::FolderRef {
            account: AccountId::try_from(account).unwrap(),
            key: "inbox".to_owned(),
        },
    })
    .await;
}

fn test_app(accounts: Vec<Account<WindowProvider>>) -> App<WindowProvider> {
    test_app_connecting(accounts, None)
}

fn test_app_connecting(
    accounts: Vec<Account<WindowProvider>>,
    connector: Option<Box<dyn super::MailboxConnector<WindowProvider>>>,
) -> App<WindowProvider> {
    App::new(
        Engine::open_in_memory().unwrap(),
        accounts,
        TimeZoneInit {
            device_zone: TimeZoneId::utc(),
            prefs_path: None,
        },
        connector,
        std::sync::Arc::new(SilentObserver),
        Telemetry::off(),
    )
}

fn account(id: &str, provider: WindowProvider) -> Account<WindowProvider> {
    Account {
        id: AccountId::try_from(id).unwrap(),
        providers: vec![provider].into(),
        calendar_provider: None,
        meetings: None,
        contact_providers: Vec::new(),
        identity: EmailAddress::new(format!("me@{id}.local")),
        dialled: true,
        uses_mail: true,
    }
}

fn window_provider() -> WindowProvider {
    WindowProvider::new(vec![
        dated_message("recent", "Recent mail", 1),
        dated_message("middle", "Middle mail", 4),
        dated_message("old", "Old mail", 7),
    ])
}

fn dated_message(key: &str, subject: &str, months_ago: u16) -> Message {
    let date = SyncDepth::Months(months_ago)
        .cutoff(time::OffsetDateTime::now_utc().date())
        .unwrap();
    let mut message = Message::new(
        MessageId::try_from(key).unwrap(),
        Memberships::of_one(MailboxId::try_from("inbox").unwrap()),
    );
    message.envelope.subject = Some(subject.to_owned());
    message.received_at =
        Some(UtcDateTime::new(date.year(), u8::from(date.month()), date.day(), 12, 0, 0).unwrap());
    message
}

async fn stored_keys(app: &App<WindowProvider>, account: &str) -> Vec<String> {
    let account = AccountId::try_from(account).unwrap();
    let mut keys: Vec<String> = app
        .engine
        .messages(&account)
        .await
        .unwrap()
        .into_iter()
        .map(|message| message.id.key().as_str().to_owned())
        .collect();
    keys.sort();
    keys
}

async fn account_depth(app: &App<WindowProvider>, account: &str) -> u16 {
    app.sync_settings()
        .await
        .accounts
        .into_iter()
        .find(|row| row.account_id == account)
        .map_or(0, |row| row.sync_depth_months)
}

/// A just-added account's list has no rows because nothing has arrived yet, not because the
/// window holds none: from the moment it is added until its first download has ended, it
/// explains nothing, and then says what it found.
#[tokio::test]
async fn a_list_explains_nothing_until_a_new_accounts_first_download_has_ended() {
    let app = test_app(Vec::new());
    app.dispatch(super::Intent::RefreshMail).await;
    let id = AccountId::try_from("acct").unwrap();

    app.add_new_account_deferred(account("acct", WindowProvider::new(Vec::new())))
        .await;
    assert_eq!(
        app.mailbox_list().empty_reason,
        None,
        "a download still to start has not found the list empty",
    );

    app.sync_added_mail(&id).await;
    assert!(
        app.mailbox_list().empty_reason.is_some(),
        "once the download has ended, an empty list says why",
    );
}

/// A first download that failed read nothing, so the list still does not know it is empty: it
/// explains nothing until a pass has read the account's inbox.
#[tokio::test]
async fn a_list_explains_nothing_after_a_new_accounts_first_download_failed() {
    let app = test_app(Vec::new());
    app.dispatch(super::Intent::RefreshMail).await;
    let id = AccountId::try_from("acct").unwrap();
    app.add_new_account_deferred(account("acct", WindowProvider::failing()))
        .await;

    app.sync_added_mail(&id).await;

    assert_eq!(app.mailbox_list().empty_reason, None);
}

#[path = "tests_depth_during_sync.rs"]
mod during_sync;
#[path = "tests_folder_depth.rs"]
mod folder_depth;
#[path = "tests_folder_depth_fetch.rs"]
mod folder_depth_fetch;
#[path = "tests_list_count.rs"]
mod list_count;
