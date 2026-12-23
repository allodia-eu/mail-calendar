//! Purging the store's data for accounts the host no longer lists.

use engine_api::{AccountId, Provider};

use crate::App;

impl<P: Provider> App<P> {
    /// Purges what the store holds for accounts this app does not list, then reclaims the space.
    /// Data survives there when an account was removed while the app was not running, or when
    /// the host changed how it derives an account id.
    ///
    /// Call it once at start-up, with every configured account registered and before anything
    /// syncs. With no account listed it does nothing: the engine refuses an empty list, and a
    /// host with no accounts has nothing to tell the store to keep. Returns how many accounts
    /// were purged.
    pub async fn forget_unlisted_accounts(&self) -> usize {
        let keep: Vec<AccountId> = self
            .accounts
            .read()
            .await
            .iter()
            .map(|account| account.id.clone())
            .collect();
        if keep.is_empty() {
            return 0;
        }
        match self.engine.forget_unlisted_accounts(&keep).await {
            Ok(purged) if purged.is_empty() => 0,
            Ok(purged) => {
                log::info!(
                    "account-gc: purged the stored data of {} unlisted account(s)",
                    purged.len()
                );
                // A re-added account of the same id must not bring its old depths back.
                {
                    let mut settings = self
                        .sync_settings
                        .lock()
                        .expect("sync-settings mutex poisoned");
                    for account in &purged {
                        settings.forget_account_folders(account.as_str());
                    }
                }
                for account in &purged {
                    self.folder_counts.mail_cleared(Some(account));
                }
                self.invalidate_list_cache();
                self.reclaim_freed_space("account-gc").await;
                purged.len()
            }
            Err(err) => {
                log::warn!("account-gc: the store could not forget unlisted accounts: {err}");
                0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use engine_api::AccountId;

    use crate::{
        Intent,
        tests_fakes::{FakeProvider, account, app, message},
    };

    async fn two_synced_accounts() -> crate::App<FakeProvider> {
        let surfaces = Arc::new(Mutex::new(Vec::new()));
        let app = app(
            vec![
                account(
                    "acct-1",
                    FakeProvider::with(vec![message("m1", "INBOX", "One")]),
                ),
                account(
                    "acct-2",
                    FakeProvider::with(vec![message("m2", "INBOX", "Two")]),
                ),
            ],
            &surfaces,
        );
        app.dispatch(Intent::RefreshMail).await;
        app
    }

    async fn stored(app: &crate::App<FakeProvider>) -> Vec<String> {
        app.engine
            .stored_accounts()
            .await
            .unwrap()
            .iter()
            .map(|account| account.as_str().to_owned())
            .collect()
    }

    #[tokio::test]
    async fn data_left_under_an_account_the_app_no_longer_lists_is_purged() {
        let app = two_synced_accounts().await;
        assert_eq!(stored(&app).await, ["acct-1", "acct-2"]);
        let gone = AccountId::try_from("acct-2").unwrap();
        app.accounts
            .write()
            .await
            .retain(|account| account.id != gone);

        assert_eq!(app.forget_unlisted_accounts().await, 1);

        assert_eq!(stored(&app).await, ["acct-1"]);
    }

    #[tokio::test]
    async fn a_purged_account_takes_its_deepened_folders_with_it() {
        let app = two_synced_accounts().await;
        for id in ["acct-1", "acct-2"] {
            app.sync_settings.lock().unwrap().set_folder_override(
                id,
                "INBOX",
                mailcal_account::SyncDepth::AllTime,
            );
        }
        let gone = AccountId::try_from("acct-2").unwrap();
        app.accounts
            .write()
            .await
            .retain(|account| account.id != gone);

        app.forget_unlisted_accounts().await;

        assert_eq!(app.deeper_folder_windows(&gone), vec![]);
        let kept = AccountId::try_from("acct-1").unwrap();
        assert_eq!(app.deeper_folder_windows(&kept).len(), 1);
    }

    #[tokio::test]
    async fn every_listed_account_keeps_its_data() {
        let app = two_synced_accounts().await;

        assert_eq!(app.forget_unlisted_accounts().await, 0);

        assert_eq!(stored(&app).await, ["acct-1", "acct-2"]);
    }

    #[tokio::test]
    async fn with_no_account_listed_nothing_is_purged() {
        let app = two_synced_accounts().await;
        app.accounts.write().await.retain(|_| false);

        assert_eq!(app.forget_unlisted_accounts().await, 0);

        assert_eq!(stored(&app).await, ["acct-1", "acct-2"]);
    }
}
