//! A refresh that is stopped between storing a removal and drawing the list again, as a change of
//! the account's sync settings stops it.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_api::{AccountId, ProviderKey};
use tokio::sync::Notify;

use crate::{
    App, Intent, MailboxConnector,
    list_feed::host_fake::{at, key},
    tests_fakes::{FakeProvider, account, app_with_connector, message},
};

/// Serves one folder in which `deleted` is gone since the last sync.
struct Deleting {
    deleted: Arc<Mutex<Vec<ProviderKey>>>,
    /// Holds the folder's sync once the removal is stored.
    held: Option<(Arc<Notify>, Arc<Notify>)>,
}

#[async_trait::async_trait]
impl MailboxConnector<FakeProvider> for Deleting {
    async fn connect_folder(&self, _: &AccountId, folder: &str) -> Option<FakeProvider> {
        let provider = FakeProvider::folder(folder, Vec::new());
        let deleted = self.deleted.lock().unwrap().clone();
        provider.late_deletions().lock().unwrap().extend(deleted);
        Some(match &self.held {
            Some((stored, finish)) => provider.held_after_commit(stored, finish),
            None => provider,
        })
    }
}

fn listed(app: &App<FakeProvider>, key: &str) -> bool {
    let rows = app.mailbox_list().rows;
    rows.iter()
        .any(|row| crate::list_feed::host_fake::name(row) == key)
}

async fn stored(app: &App<FakeProvider>, id: &AccountId, name: &str) -> bool {
    let rows = app.engine.mail_by_keys(id, &[key(name)]).await.unwrap();
    !rows.is_empty()
}

#[tokio::test]
async fn a_removal_stored_by_a_stopped_refresh_leaves_the_list_with_the_next_one() {
    let id = AccountId::try_from("acct-1").unwrap();
    for full_pass in [false, true] {
        let mail = vec![
            at(message("m1", "a", "Goes"), 1),
            at(message("m2", "a", "Stays"), 2),
        ];
        let (provider, committed, finish) = FakeProvider::blocking(mail);
        let provider = provider.bound_to("a");
        let of_the_pass = provider.late_deletions();
        let deleted = Arc::default();
        let connector = Deleting {
            deleted: Arc::clone(&deleted),
            held: Some((Arc::clone(&committed), Arc::clone(&finish))),
        };
        let accounts = vec![account("acct-1", provider)];
        let app = app_with_connector(accounts, connector, &Arc::default());
        finish.notify_one();
        app.dispatch(Intent::RefreshMail).await;
        committed.notified().await;
        assert!(listed(&app, "m1"));

        let told = if full_pass { &of_the_pass } else { &deleted };
        told.lock().unwrap().push(key("m1"));
        {
            let mut refresh: futures::future::LocalBoxFuture<'_, ()> = if full_pass {
                Box::pin(async {
                    app.refresh_account(&id).await;
                })
            } else {
                Box::pin(app.sync_watched_folder(&id, "a"))
            };
            tokio::select! {
                () = &mut refresh => panic!("the refresh is held once the removal is stored"),
                () = committed.notified() => {}
            }
            assert!(!stored(&app, &id, "m1").await);
            // The sync ends, and the list cannot be drawn without the accounts.
            let _held = app.accounts.write().await;
            finish.notify_one();
            let drawn = tokio::time::timeout(Duration::from_millis(500), refresh).await;
            assert!(drawn.is_err());
        }
        assert!(listed(&app, "m1"), "stopped before the list was drawn");

        // The server names a removal once.
        told.lock().unwrap().clear();
        finish.notify_one();
        app.sync_watched_folder(&id, "a").await;
        assert!(!listed(&app, "m1"), "full pass: {full_pass}");
    }
}

/// A background refresh ends with its time budget, whichever accounts are still at it.
#[tokio::test]
async fn a_removal_of_a_fast_account_leaves_the_list_though_a_slow_one_used_up_the_time() {
    let id = AccountId::try_from("acct-1").unwrap();
    let mail = vec![at(message("m1", "a", "Goes"), 1)];
    let fast = FakeProvider::with(mail).bound_to("a");
    let deleted = fast.late_deletions();
    let (slow, _, finish) = FakeProvider::blocking(vec![at(message("m2", "a", "Stays"), 2)]);
    let connector = Deleting {
        deleted: Arc::default(),
        held: None,
    };
    let accounts = vec![account("acct-1", fast), account("acct-2", slow)];
    let app = app_with_connector(accounts, connector, &Arc::default());
    finish.notify_one();
    app.dispatch(Intent::RefreshMail).await;
    assert!(listed(&app, "m1") && listed(&app, "m2"));

    deleted.lock().unwrap().push(key("m1"));
    let refresh = app.dispatch(Intent::RefreshMail);
    let ended = tokio::time::timeout(Duration::from_millis(500), refresh).await;
    assert!(ended.is_err(), "the slow account is still syncing");
    assert!(!stored(&app, &id, "m1").await);
    assert!(listed(&app, "m1"), "stopped before the list was drawn");

    app.sync_watched_folder(&id, "a").await;
    assert!(!listed(&app, "m1"));
    assert!(listed(&app, "m2"));
}
