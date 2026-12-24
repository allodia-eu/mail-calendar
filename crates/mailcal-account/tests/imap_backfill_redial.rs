//! An IMAP account's first download, or a folder read anew, whose connection drops partway: the
//! engine's own IMAP adapter, as the app connects it, synced into a real store.
//!
//! The server is a small IMAP responder over TLS with `QRESYNC` (RFC 7162): it names what was
//! expunged since a mod-sequence and nothing expunged before it, which is what decides whether a
//! message deleted elsewhere can still leave the store.

use std::{
    collections::BTreeSet,
    fmt::Write as _,
    sync::{Arc, Mutex},
};

use engine_api::{Engine, IgnoreCommits, StreamTuning, SyncCommit, SyncObserver};
use engine_core::{ids::AccountId, sync::SyncWindow, time::CalendarDate};
use engine_provider::Provider;
use mailcal_account::{CertificateException, ImapConnections, connect_mail_providers, load_str};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use tokio_rustls::TlsAcceptor;

/// One folder, `INBOX`.
#[derive(Default)]
struct Folder {
    uids: BTreeSet<u32>,
    uid_next: u32,
    /// Each expunged UID, at the mod-sequence its place in the list gives it.
    expunged: Vec<u32>,
    /// For each connection to drop, how many message reads are answered before, and what is
    /// expunged as it drops.
    drops: Vec<(usize, Option<u32>)>,
}

impl Folder {
    fn expunge(&mut self, uid: u32) {
        self.uids.remove(&uid);
        self.expunged.push(uid);
    }

    fn modseq(&self) -> usize {
        1 + self.expunged.len()
    }

    /// Whether the connection asking for messages is to be dropped now.
    fn drops_now(&mut self) -> bool {
        let Some((left, expunged)) = self.drops.first_mut() else {
            return false;
        };
        if *left > 0 {
            *left -= 1;
            return false;
        }
        let expunged = *expunged;
        self.drops.remove(0);
        if let Some(uid) = expunged {
            self.expunge(uid);
        }
        true
    }

    /// The untagged answer to `command`, or `None` where the connection drops instead.
    fn answer(&mut self, command: &str) -> Option<String> {
        let mut words = command.split_whitespace();
        let verb = words.next().unwrap_or_default().to_ascii_uppercase();
        let mut out = String::new();
        match verb.as_str() {
            "CAPABILITY" => out.push_str("* CAPABILITY IMAP4rev1 ENABLE CONDSTORE QRESYNC\r\n"),
            "ENABLE" => out.push_str("* ENABLED QRESYNC\r\n"),
            "LIST" => out.push_str("* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n"),
            "SELECT" | "EXAMINE" => write!(
                out,
                "* {} EXISTS\r\n* OK [UIDVALIDITY 1] v\r\n* OK [UIDNEXT {}] n\r\n\
                 * OK [HIGHESTMODSEQ {}] m\r\n",
                self.uids.len(),
                self.uid_next,
                self.modseq(),
            )
            .unwrap(),
            "UID" if command.contains("SEARCH") => {
                out.push_str("* SEARCH");
                for uid in &self.uids {
                    write!(out, " {uid}").unwrap();
                }
                out.push_str("\r\n");
            }
            "UID" if command.contains("CHANGEDSINCE") => {
                let since = command.split("CHANGEDSINCE ").nth(1).unwrap();
                let since: usize = since.split_whitespace().next().unwrap().parse().unwrap();
                for uid in &self.expunged[since - 1..] {
                    write!(out, "* VANISHED (EARLIER) {uid}\r\n").unwrap();
                }
            }
            "UID" if command.contains("ENVELOPE") => {
                if self.drops_now() {
                    return None;
                }
                let asked = uids_of(words.nth(1).unwrap());
                for uid in self.uids.intersection(&asked) {
                    write!(
                        out,
                        "* {uid} FETCH (UID {uid} FLAGS () \
                         INTERNALDATE \"18-Mar-2026 10:00:00 +0000\" RFC822.SIZE 20 \
                         ENVELOPE (NIL \"s{uid}\" NIL NIL NIL NIL NIL NIL NIL \"<m{uid}@h>\") \
                         BODY[HEADER.FIELDS (REFERENCES CONTENT-TYPE CONTENT-DISPOSITION)] \
                         \"\")\r\n"
                    )
                    .unwrap();
                }
            }
            _ => {}
        }
        Some(out)
    }
}

/// The UIDs a set names: `7`, `3:9`, or several of either.
fn uids_of(set: &str) -> BTreeSet<u32> {
    set.split(',')
        .flat_map(|part| {
            let (low, high) = part.split_once(':').unwrap_or((part, part));
            let (low, high): (u32, u32) = (low.parse().unwrap(), high.parse().unwrap());
            low.min(high)..=low.max(high)
        })
        .collect()
}

/// Serves `folder` on a loopback port, and answers it and the certificate it presents.
async fn serve(folder: Arc<Mutex<Folder>>) -> (u16, CertificateDer<'static>) {
    let key = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()]).unwrap();
    let certificate = params.self_signed(&key).unwrap().der().clone();
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let server = rustls::ServerConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![certificate.clone()],
            PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(server));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, folder) = (acceptor.clone(), Arc::clone(&folder));
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut tls = BufReader::new(tls);
                let _ = tls.write_all(b"* OK ready\r\n").await;
                let mut line = String::new();
                while matches!(tls.read_line(&mut line).await, Ok(1..)) {
                    let (tag, command) = line.trim_end().split_once(' ').unwrap_or(("*", ""));
                    let Some(answer) = folder.lock().unwrap().answer(command) else {
                        return;
                    };
                    let answer = format!("{answer}{tag} OK done\r\n");
                    if tls.write_all(answer.as_bytes()).await.is_err() {
                        return;
                    }
                    line.clear();
                }
            });
        }
    });
    (port, certificate)
}

/// An account of one folder holding the UIDs up to `highest`, connected as the app connects it,
/// and the store it syncs into.
struct Account {
    id: AccountId,
    folder: Arc<Mutex<Folder>>,
    providers: Vec<Box<dyn Provider>>,
    engine: Engine,
}

impl Account {
    async fn holding(highest: u32) -> Self {
        let folder = Arc::new(Mutex::new(Folder {
            uids: (1..=highest).collect(),
            uid_next: highest + 1,
            ..Folder::default()
        }));
        let (port, served) = serve(Arc::clone(&folder)).await;
        let exception = CertificateException::new("127.0.0.1", &served);
        let config = load_str(&format!(
            "[imap]\naddr = \"127.0.0.1:{port}\"\nserver_name = \"127.0.0.1\"\n\
             username = \"someone@example.com\"\npassword = \"secret\"\n\
             \n[[certificate_exception]]\nserver_name = \"{}\"\nsha256 = \"{}\"\n",
            exception.server_name, exception.sha256,
        ))
        .unwrap();
        let id = AccountId::try_from("someone@127.0.0.1").unwrap();
        let connections = ImapConnections::new();
        let providers = connect_mail_providers(&connections, &config, None, &id, None)
            .await
            .expect("the dial");
        Self {
            id,
            folder,
            providers,
            engine: Engine::open_in_memory().unwrap(),
        }
    }

    fn server(&self) -> std::sync::MutexGuard<'_, Folder> {
        self.folder.lock().unwrap()
    }

    /// One pass, two messages a request and a checkpoint after each; whether it ended.
    async fn sync(&self) -> bool {
        self.sync_with(StreamTuning::new(2, 0), &IgnoreCommits)
            .await
    }

    async fn sync_with(&self, tuning: StreamTuning, observer: &impl SyncObserver) -> bool {
        let synced = self
            .engine
            .sync_mail(&self.providers, &self.id, tuning, observer);
        synced.await.is_ok()
    }

    /// The subjects stored, which name the UIDs.
    async fn held(&self) -> Vec<String> {
        let messages = self.engine.messages(&self.id).await.unwrap();
        let mut held: Vec<_> = messages
            .iter()
            .map(|message| message.envelope.subject.clone().unwrap_or_default())
            .collect();
        held.sort();
        held
    }
}

/// The first attempt stores message 6 and a checkpoint, and 6 is expunged as its connection
/// drops; the second stores a checkpoint of its own and drops too.
#[tokio::test]
async fn a_message_expunged_as_a_first_download_was_cut_off_twice_does_not_stay() {
    let account = Account::holding(6).await;
    account.server().drops = vec![(1, Some(6)), (1, None)];

    assert!(!account.sync().await);
    assert!(account.sync().await);
    assert!(account.sync().await);

    assert_eq!(account.held().await, ["s1", "s2", "s3", "s4", "s5"]);
}

/// The attempt that goes on counts the messages it has left as its total, while the pass counts
/// every message it has stored.
#[tokio::test]
async fn a_download_that_goes_on_after_a_drop_does_not_count_past_its_total() {
    let account = Account::holding(6).await;
    account.server().drops = vec![(1, None)];
    let since = SyncWindow::since(CalendarDate::new(2026, 1, 1).unwrap());
    let tuning = StreamTuning::new(2, 0).within(since);
    let seen = Mutex::new(Vec::new());
    let observer = |commit: &SyncCommit<'_>| {
        seen.lock().unwrap().push((commit.fetched, commit.total));
    };

    assert!(account.sync_with(tuning, &observer).await);

    let seen = seen.into_inner().unwrap();
    assert_eq!(seen, [(2, Some(6)), (4, Some(6)), (6, Some(6))]);
}

/// The store holds message 2 from an earlier pass, and 2 is expunged before the folder is read
/// anew, as a change of the sync depth does. The attempt after the drop reads the rest of the
/// folder alone, and the server names only what was expunged since the reading began.
#[tokio::test]
#[ignore = "needs an engine whose pass after a resumed backfill reconciles"]
async fn a_message_expunged_before_a_folder_was_read_anew_does_not_stay_when_that_is_cut_off() {
    let account = Account::holding(6).await;
    assert!(account.sync().await);
    account.server().expunge(2);
    account
        .engine
        .clear_mail_cursors(&account.id)
        .await
        .unwrap();
    account.server().drops = vec![(1, None)];

    assert!(account.sync().await);
    assert!(account.sync().await);

    assert_eq!(account.held().await, ["s1", "s3", "s4", "s5", "s6"]);
}

/// The same with no drop: the folder is listed whole, so the pass itself removes the message.
#[tokio::test]
async fn a_message_expunged_before_a_folder_was_read_anew_does_not_stay() {
    let account = Account::holding(6).await;
    assert!(account.sync().await);
    account.server().expunge(2);
    account
        .engine
        .clear_mail_cursors(&account.id)
        .await
        .unwrap();

    assert!(account.sync().await);

    assert_eq!(account.held().await, ["s1", "s3", "s4", "s5", "s6"]);
}
