//! Gated live check that a JMAP account's mail stays true to the server when connections die
//! partway through a pass: the app's provider syncs the harness's Stalwart through a relay that
//! drops the connection of the request for mail a test names.
//!
//! It skips unless `STALWART_HTTP_ADDR` is set. The messages it makes are drafts in the account's
//! own mailbox, removed at the end; nothing is sent.
//!
//! ```sh
//! STALWART_HTTP_ADDR=127.0.0.1:28080 \
//!   cargo test -p mailcal-account --test live -- live_jmap_sync:: --nocapture
//! ```

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use engine_api::{AccountId, EmailAddress, Engine, IgnoreCommits, ProviderKey, StreamTuning};
use engine_core::{ids::MessageIdHeader, mail::MessageMetadata};
use engine_provider::{Draft, Provider};
use mailcal_account::{JmapAccountConfig, Secret, connect_jmap_mail_providers};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// Passes bytes between the app and the server, and drops the connection of one request for mail.
#[derive(Default)]
struct Relay {
    armed: AtomicBool,
    /// How many requests for mail are still passed on before the one that is dropped.
    passed_on: AtomicUsize,
    dropped: AtomicUsize,
}

impl Relay {
    /// Starts a relay to `server` and answers the address it listens on.
    async fn start(self: &Arc<Self>, server: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let relay = Arc::clone(self);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let upstream = TcpStream::connect(&server).await.unwrap();
                tokio::spawn(Arc::clone(&relay).carry(client, upstream));
            }
        });
        address
    }

    /// Passes the next `n` requests for mail on and drops the connection of the one after them.
    fn drop_after(&self, n: usize) {
        self.passed_on.store(n, Ordering::SeqCst);
        self.armed.store(true, Ordering::SeqCst);
    }

    fn dropped(&self) -> usize {
        self.dropped.load(Ordering::SeqCst)
    }

    async fn carry(self: Arc<Self>, client: TcpStream, server: TcpStream) {
        let (mut from_client, mut to_client) = client.into_split();
        let (mut from_server, mut to_server) = server.into_split();
        let answers = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut from_server, &mut to_client).await;
        });
        let mut bytes = vec![0; 64 * 1024];
        while let Ok(read @ 1..) = from_client.read(&mut bytes).await {
            if self.drops(&bytes[..read]) || to_server.write_all(&bytes[..read]).await.is_err() {
                break;
            }
        }
        answers.abort();
    }

    fn drops(&self, sent: &[u8]) -> bool {
        let for_mail = String::from_utf8_lossy(sent).contains("\"Email/");
        if !for_mail || !self.armed.load(Ordering::SeqCst) {
            return false;
        }
        let left = self
            .passed_on
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
        if left.is_ok() {
            return false;
        }
        self.armed.store(false, Ordering::SeqCst);
        self.dropped.fetch_add(1, Ordering::SeqCst);
        true
    }
}

async fn connect(address: &str) -> (AccountId, Vec<Box<dyn Provider>>) {
    let config = JmapAccountConfig {
        email: "alice@test.local".to_owned(),
        base_url: format!("http://{address}"),
        password: Some(Secret::new("harness-alice-pw".to_owned())),
        token: None,
        oauth: None,
        shape: mailcal_account::AccountShape::default(),
    };
    let account = config.account_id().unwrap();
    let providers = connect_jmap_mail_providers(&config, None, None)
        .await
        .expect("connect the JMAP provider");
    (account, providers)
}

/// Stores a draft no pass has seen and answers its key.
async fn store_draft(direct: &dyn Provider, account: &AccountId, name: &str) -> ProviderKey {
    let marker = format!("jmap-sync-{}-{name}", std::process::id());
    let alice = EmailAddress::new("alice@test.local");
    let draft = Draft::new(
        MessageIdHeader::try_from(format!("{marker}@test.local")).unwrap(),
        alice.clone(),
        vec![alice],
        marker,
        "Stored by a live check.",
    );
    direct
        .put_draft(account, &draft, None, &MessageMetadata::default())
        .await
        .expect("store a draft")
        .key
}

/// One pass of `page` messages or changes a request, and whether it ended.
async fn sync(
    engine: &Engine,
    (account, providers): &(AccountId, Vec<Box<dyn Provider>>),
    page: usize,
) -> bool {
    let tuning = StreamTuning::new(page, page);
    let report = engine
        .sync_mail(providers, account, tuning, &IgnoreCommits)
        .await;
    if let Some(error) = report.first_error() {
        eprintln!("the pass failed: {error}");
    }
    report.is_ok()
}

async fn held(engine: &Engine, account: &AccountId) -> BTreeSet<ProviderKey> {
    let messages = engine.messages(account).await.unwrap();
    messages.iter().map(|m| m.id.key().clone()).collect()
}

#[tokio::test]
async fn mail_destroyed_around_a_dropped_connection_does_not_stay() {
    let Ok(server) = std::env::var("STALWART_HTTP_ADDR") else {
        eprintln!("skipping jmap sync live test: STALWART_HTTP_ADDR unset");
        return;
    };
    let (_, direct) = connect(&server).await;
    let direct = direct[0].as_ref();
    let relay = Arc::new(Relay::default());
    let app = connect(&relay.start(server).await).await;
    let account = &app.0;
    assert!(app.1[0].mail_feed(account).is_some(), "read by its feed");
    let engine = Engine::open_in_memory().unwrap();

    // A listing that dies after its first page, and the newest message, which was on it, destroyed.
    let listed = store_draft(direct, account, "listed").await;
    relay.drop_after(1);
    assert!(!sync(&engine, &app, 5).await);
    assert_eq!(relay.dropped(), 1);
    assert!(held(&engine, account).await.contains(&listed));
    direct.delete_draft(account, &listed).await.unwrap();
    assert!(sync(&engine, &app, 5).await);
    let after_listing = held(&engine, account).await;
    assert!(!after_listing.contains(&listed));

    // A delta that dies after its first page.
    let mut stored = Vec::new();
    for name in ["one", "two", "three", "four"] {
        stored.push(store_draft(direct, account, name).await);
    }
    relay.drop_after(1);
    assert!(!sync(&engine, &app, 2).await);
    assert_eq!(relay.dropped(), 2);
    let reached = held(&engine, account).await;
    let seen = stored.iter().filter(|key| reached.contains(*key)).count();
    assert!(
        (1..stored.len()).contains(&seen),
        "{seen} of the first page"
    );
    for key in stored.iter().filter(|key| reached.contains(*key)) {
        direct.delete_draft(account, key).await.unwrap();
    }
    assert!(sync(&engine, &app, 2).await);
    let ended = held(&engine, account).await;
    for key in &stored {
        assert_eq!(ended.contains(key), !reached.contains(key), "{key:?}");
    }

    // A connection dead before the first item is replaced within the pass.
    relay.drop_after(0);
    assert!(sync(&engine, &app, 5).await);
    assert_eq!(relay.dropped(), 3);

    // What the interrupted passes left is what a first sync of the same mailbox holds.
    let fresh = Engine::open_in_memory().unwrap();
    assert!(sync(&fresh, &app, 50).await);
    assert_eq!(held(&engine, account).await, held(&fresh, account).await);

    for key in stored.iter().filter(|key| !reached.contains(*key)) {
        direct.delete_draft(account, key).await.unwrap();
    }
}
