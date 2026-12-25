//! Gated live check that a JMAP account's mail stays true to the server when connections die
//! partway through a pass: the app's provider syncs the harness's Stalwart through a relay that
//! drops the connection of the request for mail a test names.
//!
//! It skips unless `STALWART_HTTP_ADDR` is set. The messages it makes are drafts in the account's
//! own mailbox, removed at the end, a failed one included; nothing is sent.
//!
//! ```sh
//! STALWART_HTTP_ADDR=127.0.0.1:28080 \
//!   cargo test -p mailcal-account --test live -- live_jmap_sync:: --nocapture
//! ```

use std::{
    collections::{BTreeSet, VecDeque},
    future::Future,
    panic::{AssertUnwindSafe, resume_unwind},
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use engine_api::{AccountId, EmailAddress, Engine, IgnoreCommits, ProviderKey, StreamTuning};
use engine_core::{ids::MessageIdHeader, mail::MessageMetadata};
use engine_provider::{Draft, Provider};
use futures::FutureExt;
use mailcal_account::{JmapAccountConfig, Secret, connect_jmap_mail_providers};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

type Then = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Passes bytes between the app and the server, and drops the connection of the requests for mail
/// it is told to.
#[derive(Default)]
struct Relay {
    /// The drops to come, in turn: how many requests for mail are still passed on before each,
    /// and what is done as the connection drops.
    drops: Mutex<VecDeque<(usize, Then)>>,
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

    /// Passes `n` more requests for mail on and drops the connection of the one after them.
    fn drop_after(&self, n: usize) {
        self.drop_after_then(n, async {});
    }

    /// The same, with `then` done before the app learns that the connection is gone.
    fn drop_after_then(&self, n: usize, then: impl Future<Output = ()> + Send + 'static) {
        self.drops.lock().unwrap().push_back((n, Box::pin(then)));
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
            if let Some(then) = self.drops(&bytes[..read]) {
                then.await;
                break;
            }
            if to_server.write_all(&bytes[..read]).await.is_err() {
                break;
            }
        }
        answers.abort();
    }

    /// What to do as the connection of the request `sent` is dropped, if it is to be.
    fn drops(&self, sent: &[u8]) -> Option<Then> {
        if !String::from_utf8_lossy(sent).contains("\"Email/") {
            return None;
        }
        let mut drops = self.drops.lock().unwrap();
        let (left, _) = drops.front_mut()?;
        if let Some(fewer) = left.checked_sub(1) {
            *left = fewer;
            return None;
        }
        self.dropped.fetch_add(1, Ordering::SeqCst);
        drops.pop_front().map(|(_, then)| then)
    }
}

/// The drafts made on the server, beside the app: through a connection of their own.
struct Drafts {
    account: AccountId,
    providers: Vec<Box<dyn Provider>>,
    stored: Mutex<BTreeSet<ProviderKey>>,
}

impl Drafts {
    /// Stores a draft no pass has seen and answers its key.
    async fn store(&self, name: &str) -> ProviderKey {
        let marker = format!("jmap-sync-{}-{name}", std::process::id());
        let alice = EmailAddress::new("alice@test.local");
        let draft = Draft::new(
            MessageIdHeader::try_from(format!("{marker}@test.local")).unwrap(),
            alice.clone(),
            vec![alice],
            marker,
            "Stored by a live check.",
        );
        let stored = self.providers[0]
            .put_draft(&self.account, &draft, None, &MessageMetadata::default())
            .await
            .expect("store a draft");
        self.stored.lock().unwrap().insert(stored.key.clone());
        stored.key
    }

    async fn destroy(&self, key: &ProviderKey) {
        self.providers[0]
            .delete_draft(&self.account, key)
            .await
            .expect("destroy a draft");
        self.stored.lock().unwrap().remove(key);
    }

    async fn destroy_all(&self) {
        let left = self.stored.lock().unwrap().clone();
        for key in &left {
            self.destroy(key).await;
        }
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
    let (account, providers) = connect(&server).await;
    let drafts = Arc::new(Drafts {
        account,
        providers,
        stored: Mutex::default(),
    });
    let checked = AssertUnwindSafe(check(server, &drafts))
        .catch_unwind()
        .await;
    drafts.destroy_all().await;
    if let Err(failed) = checked {
        resume_unwind(failed);
    }
}

async fn check(server: String, drafts: &Arc<Drafts>) {
    let relay = Arc::new(Relay::default());
    let app = connect(&relay.start(server).await).await;
    let account = &app.0;
    assert!(app.1[0].mail_feed(account).is_some(), "read by its feed");
    let engine = Engine::open_in_memory().unwrap();

    // A listing that dies after its first page is made again within the pass. The newest message
    // was on that page, and is destroyed before the second attempt.
    let listed = drafts.store("listed").await;
    let (theirs, lost) = (Arc::clone(drafts), listed.clone());
    relay.drop_after_then(1, async move { theirs.destroy(&lost).await });
    assert!(sync(&engine, &app, 5).await);
    assert_eq!(relay.dropped(), 1);
    assert!(!held(&engine, account).await.contains(&listed));

    // One that dies twice fails, and leaves what it listed for the next pass to settle.
    let engine = Engine::open_in_memory().unwrap();
    let listed = drafts.store("listed-twice").await;
    relay.drop_after(1);
    relay.drop_after(1);
    assert!(!sync(&engine, &app, 5).await);
    assert_eq!(relay.dropped(), 3);
    assert!(held(&engine, account).await.contains(&listed));
    drafts.destroy(&listed).await;
    assert!(sync(&engine, &app, 5).await);
    assert!(!held(&engine, account).await.contains(&listed));

    // A delta that dies after its first page.
    let mut stored = Vec::new();
    for name in ["one", "two", "three", "four"] {
        stored.push(drafts.store(name).await);
    }
    relay.drop_after(1);
    assert!(!sync(&engine, &app, 2).await);
    assert_eq!(relay.dropped(), 4);
    let reached = held(&engine, account).await;
    let seen = stored.iter().filter(|key| reached.contains(*key)).count();
    assert!(
        (1..stored.len()).contains(&seen),
        "{seen} of the first page"
    );
    for key in stored.iter().filter(|key| reached.contains(*key)) {
        drafts.destroy(key).await;
    }
    assert!(sync(&engine, &app, 2).await);
    let ended = held(&engine, account).await;
    for key in &stored {
        assert_eq!(ended.contains(key), !reached.contains(key), "{key:?}");
    }

    // A connection dead before the first item is replaced within the pass.
    relay.drop_after(0);
    assert!(sync(&engine, &app, 5).await);
    assert_eq!(relay.dropped(), 5);

    // What the interrupted passes left is what a first sync of the same mailbox holds.
    let fresh = Engine::open_in_memory().unwrap();
    assert!(sync(&fresh, &app, 50).await);
    assert_eq!(held(&engine, account).await, held(&fresh, account).await);
}
