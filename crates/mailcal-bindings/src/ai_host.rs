//! What the bindings give the writing assistant (`mailcal_app::ai::AiHost`): the socket, the
//! runtime and the keystore entry its own endpoint's key is kept in.
//!
//! The key is a secret, so it is an entry in the host's secure store under a reserved id, as the
//! Allodia grant is, written through the one port every credential takes
//! ([`crate::credential_store`]). It is taken out of the stored configs at launch before any mail
//! parser sees it ([`take_stored`]), and a client asks [`is_reserved_config`] rather than
//! recognising the entry itself.

use std::{future::Future, pin::Pin, sync::Arc};

use mailcal_ai::HttpTransport;
use mailcal_app::ai::{AiCancel, AiHost, KeyNotStored};
use serde::{Deserialize, Serialize};

use crate::{
    account_registry::StoredAccounts, ai_transport::AiTransport, credential_store::CredentialWrites,
};

/// The secure-store id the key is kept under.
const KEY_ID: &str = "ai-endpoint";

/// The stored document: one `[ai_endpoint]` table, which no mail config has.
#[derive(Serialize, Deserialize)]
struct StoredKey {
    ai_endpoint: KeyTable,
}

#[derive(Serialize, Deserialize)]
struct KeyTable {
    key: String,
}

fn from_toml(config: &str) -> Option<String> {
    toml::from_str::<StoredKey>(config)
        .ok()
        .map(|stored| stored.ai_endpoint.key)
        .filter(|key| !key.trim().is_empty())
}

/// Takes the own endpoint's key out of the host's stored configs, leaving the mail accounts.
/// Called at launch, unconditionally, for the reason `allodia::take_stored` is.
pub(crate) fn take_stored(configs: &mut Vec<String>) -> Option<String> {
    let mut found = None;
    configs.retain(|config| match from_toml(config) {
        Some(key) => {
            found = found.take().or(Some(key));
            false
        }
        None => true,
    });
    found
}

/// Puts each of the core's own entries in `configs` as this process last stored it, and leaves out
/// one it has erased since the host read them. A mail account's is looked at as it is opened.
/// Beside another core of this process, that one's stays the last, whatever the host read. Each
/// under its write lock, so what is being stored for it is stored first.
pub(crate) fn bring_up_to_date(configs: &mut Vec<String>, stored: &Arc<StoredAccounts>) {
    let documents = stored.documents();
    let alone = Arc::strong_count(stored) == 1;
    let read = std::mem::take(configs);
    configs.extend(read.into_iter().filter_map(|config| {
        let id = if from_toml(&config).is_some() {
            KEY_ID.to_owned()
        } else if let Ok(zoom) = mailcal_account::load_zoom_str(&config) {
            zoom.account_id().ok()?.as_str().to_owned()
        } else if crate::allodia::is_allodia_account_config(config.clone()) {
            crate::allodia::ACCOUNT_ID.to_owned()
        } else {
            return Some(config);
        };
        stored.writing(&id, || {
            let newest = documents.newest(&config);
            if documents.read(&id, &config) && alone {
                documents.overtaken(&id, &config);
            }
            newest
        })
    }));
}

/// Whether a stored entry is one of the core's own rather than a mail account: the Allodia grant,
/// the own endpoint's key, or a Zoom account's grant.
///
/// A client asks it where it counts mail accounts (a first run is one with none) and where a
/// debug launch that connects a canned account carries the stored entries that are not mail
/// accounts over. Asked rather than matched, because the stored shapes are the core's.
#[must_use]
#[uniffi::export]
pub fn is_reserved_config(config: String) -> bool {
    from_toml(&config).is_some()
        || crate::zoom::is_zoom_config(&config)
        || crate::allodia::is_allodia_account_config(config)
}

/// Whether an entry stored under `account_id` is one of the core's own, as [`is_reserved_config`]
/// says of its content.
///
/// For an entry the store lists and will not give up: a client that reads no mail account has
/// failed to open the mailbox only if one of the refused entries may be a mail account.
#[must_use]
#[uniffi::export]
pub fn is_reserved_id(account_id: &str) -> bool {
    account_id == KEY_ID
        || account_id == crate::allodia::ACCOUNT_ID
        || mailcal_account::is_zoom_account_id(account_id)
}

/// The host the assistant runs on.
pub(crate) struct BindingsAiHost {
    handle: tokio::runtime::Handle,
    credential_store: Arc<CredentialWrites>,
    /// The transport in place of the network, for an in-memory boot, which reaches nobody.
    offline: Option<fn() -> Box<dyn HttpTransport>>,
}

impl BindingsAiHost {
    pub(crate) fn new(
        handle: tokio::runtime::Handle,
        credential_store: Arc<CredentialWrites>,
    ) -> Self {
        Self {
            handle,
            credential_store,
            offline: None,
        }
    }

    /// A host that reaches no network: every request goes to what `transport` makes.
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    pub(crate) fn offline(
        handle: tokio::runtime::Handle,
        credential_store: Arc<CredentialWrites>,
        transport: fn() -> Box<dyn HttpTransport>,
    ) -> Self {
        Self {
            offline: Some(transport),
            ..Self::new(handle, credential_store)
        }
    }
}

impl AiHost for BindingsAiHost {
    fn transport(&self, cancel: AiCancel) -> Box<dyn HttpTransport> {
        if let Some(offline) = self.offline {
            return offline();
        }
        match AiTransport::new(self.handle.clone(), cancel) {
            Ok(transport) => Box::new(transport),
            Err(_) => {
                log::warn!("ai: no client could be built over the TLS policy");
                Box::new(NoTransport)
            }
        }
    }

    fn wait(&self, work: Pin<Box<dyn Future<Output = ()> + Send + '_>>) {
        crate::runtime::drive(&self.handle, move || work);
    }

    fn store_endpoint_key(&self, key: Option<&str>) -> Result<(), KeyNotStored> {
        let written = match key {
            Some(key) => toml::to_string(&StoredKey {
                ai_endpoint: KeyTable {
                    key: key.to_owned(),
                },
            })
            .map_err(|_| KeyNotStored)
            .and_then(|stored| {
                self.credential_store
                    .store_new(KEY_ID, stored, || ())
                    .map_err(|_| KeyNotStored)
            }),
            // Refused, the key stays in use.
            None => self
                .credential_store
                .erase_if(KEY_ID, || true, || ())
                .map_err(|_| KeyNotStored),
        };
        if written.is_err() {
            log::warn!("ai: the keystore refused the endpoint's key");
        }
        written
    }
}

/// A transport for a build whose TLS policy yields no client: every request is no answer.
struct NoTransport;

impl HttpTransport for NoTransport {
    fn post_json(
        &self,
        _request: mailcal_ai::HttpRequest<'_>,
    ) -> Result<mailcal_ai::HttpResponse, mailcal_ai::TransportFailed> {
        Err(mailcal_ai::TransportFailed)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use mailcal_app::ai::AiHost;

    use super::{BindingsAiHost, is_reserved_config, is_reserved_id, take_stored};
    use crate::{
        account_registry::StoredAccounts,
        credential_store::{AccountCredentialStore, CredentialStoreError, CredentialWrites},
    };

    const KEY: &str = "[ai_endpoint]\nkey = \"sk-local\"\n";

    #[derive(Default)]
    struct Store(Mutex<Vec<(String, Option<String>)>>);

    impl AccountCredentialStore for Store {
        fn persist(&self, id: String, config: String) -> Result<(), CredentialStoreError> {
            self.0.lock().unwrap().push((id, Some(config)));
            Ok(())
        }

        fn delete(&self, id: String) -> Result<(), CredentialStoreError> {
            self.0.lock().unwrap().push((id, None));
            Ok(())
        }
    }

    #[test]
    fn the_key_is_taken_out_of_the_stored_configs_before_any_mail_parser_sees_it() {
        let mut configs = vec!["[imap]\nhost = \"x\"\n".to_owned(), KEY.to_owned()];
        assert_eq!(take_stored(&mut configs).as_deref(), Some("sk-local"));
        assert_eq!(configs, ["[imap]\nhost = \"x\"\n"]);
    }

    #[test]
    fn both_reserved_entries_are_recognised_and_a_mail_account_is_not() {
        assert!(is_reserved_config(KEY.to_owned()));
        assert!(is_reserved_config(
            "[allodia]\nemail = \"a@b.eu\"\nrefresh_token = \"r\"\n".to_owned()
        ));
        assert!(!is_reserved_config("[imap]\nhost = \"x\"\n".to_owned()));
        assert!(!is_reserved_config(
            "[ai_endpoint]\nkey = \" \"\n".to_owned()
        ));
    }

    /// Every id a mail account can have names its login and its server, whichever provider it is.
    #[test]
    fn the_ids_the_core_keeps_for_itself_are_recognised_and_a_mail_accounts_is_not() {
        let zoom = mailcal_account::ZoomConfig {
            email: "Alice@example.com".to_owned(),
            client_id: "zoom-client".to_owned(),
            redirect_uri: "http://127.0.0.1/zoom".to_owned(),
            refresh_token: mailcal_account::Secret::new("refresh".to_owned()),
            sign_in_ended: false,
        };
        for id in [
            "ai-endpoint",
            crate::allodia::ACCOUNT_ID,
            zoom.account_id().unwrap().as_str(),
        ] {
            assert!(is_reserved_id(id), "{id}");
        }
        for id in [
            "alice@example.com@imap.example.com",
            "alice@example.com@jmap:api.example.com",
            "alice@example.com@graph.microsoft.com",
            "alice@dav:cloud.example",
            "alice@zoom.us@imap.zoom.us",
            "alice@zoom.us",
            "",
        ] {
            assert!(!is_reserved_id(id), "{id}");
        }
    }

    /// What the host writes is what the next launch takes back out.
    #[test]
    fn a_key_written_reads_back_at_the_next_launch_and_a_removal_deletes_the_entry() {
        let store = Arc::new(Store::default());
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let host = BindingsAiHost::new(
            runtime.handle().clone(),
            CredentialWrites::new(
                Arc::clone(&store) as Arc<dyn AccountCredentialStore>,
                &crate::account_registry::AccountRegistry::new(),
            ),
        );
        host.store_endpoint_key(Some("sk-new")).unwrap();
        host.store_endpoint_key(None).unwrap();
        let written = store.0.lock().unwrap().clone();
        assert_eq!(written.len(), 2);
        assert_eq!(written[0].0, "ai-endpoint");
        let mut configs = vec![written[0].1.clone().unwrap()];
        assert_eq!(take_stored(&mut configs).as_deref(), Some("sk-new"));
        assert_eq!(written[1], ("ai-endpoint".to_owned(), None));
    }

    /// What is still being stored is what the next core has to open the entry from.
    #[test]
    fn an_entry_that_is_being_stored_is_looked_at_after_that() {
        let stored = Arc::new(StoredAccounts::default());
        let newer = KEY.replace("local", "newer");
        stored.documents().read("ai-endpoint", KEY);
        let (held, holding) = std::sync::mpsc::channel();
        let configs = std::thread::scope(|scope| {
            scope.spawn(|| {
                stored.writing("ai-endpoint", || {
                    held.send(()).unwrap();
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    stored.documents().stored("ai-endpoint", &newer);
                });
            });
            holding.recv().unwrap();
            let mut configs = vec![KEY.to_owned()];
            super::bring_up_to_date(&mut configs, &stored);
            configs
        });
        assert_eq!(configs, [newer]);
    }

    /// Only a build that can sign in to Allodia installs the relay. Without it a stored grant
    /// reaches nothing, and a request has nowhere to go until an own endpoint is set up.
    #[test]
    fn only_a_build_with_the_allodia_sign_in_has_a_relay() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let dir = crate::tests::temp_data_dir("ai-relay-installed");
        let app = crate::MailcalApp::new_accounts(
            Box::new(crate::tests::ChannelObserver { tx }),
            Box::new(crate::tests::NullLogger),
            crate::LogLevel::Info,
            Vec::new(),
            dir.to_string_lossy().into_owned(),
            "Etc/UTC".to_owned(),
            crate::analytics::test_device(),
            Box::new(crate::tests::RecordingStoreHandle(Arc::default())),
        )
        .expect("the app boots");
        *app.allodia.lock().unwrap() = Some(crate::allodia::StoredAccount {
            id: None,
            email: "person@example.eu".to_owned(),
            name: None,
            refresh_token: "refresh".to_owned(),
            granted_scopes: None,
            end_session_endpoint: None,
        });
        let route = app.app.ai_route();
        if cfg!(feature = "allodia-license") {
            assert_eq!(route, Ok(mailcal_app::ai::AiRoute::Relay));
        } else {
            assert_eq!(route, Err(mailcal_app::ai::AiFailure::NowhereToSend));
        }
    }
}
