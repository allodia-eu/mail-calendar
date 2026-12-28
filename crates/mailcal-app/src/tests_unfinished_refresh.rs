//! A refresh that is stopped between storing a removal and drawing the list again, as a change of
//! the account's sync settings stops it.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use engine_api::{AccountId, ProviderKey};

use crate::{
    App, Intent, MailboxConnector,
    list_feed::host_fake::{at, key},
    tests_fakes::{FakeProvider, account, app_with_connector, message},
};

/// Serves one folder in which `deleted` is gone since the last sync.
struct Deleting {
    deleted: Arc<Mutex<Vec<ProviderKey>>>,
}

#[async_trait::async_trait]
impl MailboxConnector<FakeProvider> for Deleting {
    async fn connect_folder(&self, _: &AccountId, folder: &str) -> Option<FakeProvider> {
        let provider = FakeProvider::folder(folder, Vec::new());
        let deleted = self.deleted.lock().unwrap().clone();
        provider.late_deletions().lock().unwrap().extend(deleted);
        Some(provider)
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
        let provider = FakeProvider::with(mail).bound_to("a");
        let of_the_pass = provider.late_deletions();
        let deleted = Arc::default();
        let connector = Deleting {
            deleted: Arc::clone(&deleted),
        };
        let accounts = vec![account("acct-1", provider)];
        let app = app_with_connector(accounts, connector, &Arc::default());
        app.dispatch(Intent::RefreshMail).await;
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
            while stored(&app, &id, "m1").await {
                assert!(futures::poll!(&mut refresh).is_pending());
                tokio::task::yield_now().await;
            }
            // The sync ends, and the list cannot be drawn without the accounts.
            let _held = app.accounts.write().await;
            let drawn = tokio::time::timeout(Duration::from_millis(500), refresh).await;
            assert!(drawn.is_err());
        }
        assert!(listed(&app, "m1"), "stopped before the list was drawn");

        // The server names a removal once.
        told.lock().unwrap().clear();
        app.sync_watched_folder(&id, "a").await;
        assert!(!listed(&app, "m1"), "full pass: {full_pass}");
    }
}
