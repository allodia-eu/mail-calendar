//! The scripted server, and an account synced from it.
//!
//! It is a small IMAP responder over TLS with `QRESYNC` (RFC 7162): it names what changed or was
//! expunged since a mod-sequence and nothing before it, which is what decides whether a message
//! deleted elsewhere can still leave the store.

use std::{
    collections::BTreeSet,
    fmt::Write as _,
    sync::{Arc, Mutex},
};

use engine_api::{Engine, IgnoreCommits, MailSyncReport, StreamTuning, SyncObserver};
use engine_core::{ids::AccountId, mail::SystemKeyword, sync::SyncWindow, time::CalendarDate};
use engine_provider::{MailEdit, Provider};
use mailcal_account::{CertificateException, ImapConnections, connect_mail_providers, load_str};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use time::{Date, Month, format_description::BorrowedFormatItem, macros::format_description};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use tokio_rustls::TlsAcceptor;

/// A day as IMAP writes it.
const DAY: &[BorrowedFormatItem<'_>] =
    format_description!("[day padding:none]-[month repr:short]-[year]");

/// A change another client made, or one whose answer was lost.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Expunged(u32),
    Flagged(u32),
}

/// One folder, `INBOX`.
#[derive(Default)]
pub(crate) struct Folder {
    uids: BTreeSet<u32>,
    uid_next: u32,
    /// The highest UID received in January 2026; the ones above it came in March.
    old: u32,
    /// Every change, at the mod-sequence its place in the list gives it.
    changes: Vec<Change>,
    /// For each connection to drop, how many message reads are answered before, and what is
    /// expunged as it drops.
    pub(crate) drops: Vec<(usize, Option<u32>)>,
    /// The messages listed whose content the server never gives.
    pub(crate) withheld: BTreeSet<u32>,
    /// How many times the connection drops where it is asked what changed.
    pub(crate) deltas_dropped: usize,
    /// Each command that read or searched messages.
    pub(crate) asked: Vec<String>,
}

impl Folder {
    pub(crate) fn expunge(&mut self, uid: u32) {
        self.uids.remove(&uid);
        self.changes.push(Change::Expunged(uid));
    }

    fn modseq(&self) -> usize {
        1 + self.changes.len()
    }

    fn received(&self, uid: u32) -> Date {
        let month = if uid <= self.old {
            Month::January
        } else {
            Month::March
        };
        Date::from_calendar_date(2026, month, 18).unwrap()
    }

    fn flags(&self, uid: u32) -> &'static str {
        if self.changes.contains(&Change::Flagged(uid)) {
            "\\Flagged"
        } else {
            ""
        }
    }

    /// The UIDs whose messages were fetched since [`asked`](Self::asked) was last emptied.
    pub(crate) fn fetched(&self) -> Vec<u32> {
        let reads = self.asked.iter().filter(|asked| asked.contains("ENVELOPE"));
        reads
            .flat_map(|asked| uids_of(asked.split(' ').nth(2).unwrap()))
            .collect()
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
        if verb == "UID" {
            self.asked.push(command.to_owned());
        }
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
                // `OR` joins every key of the criteria the adapter writes, or none of them.
                let criteria = command.split("SEARCH ").nth(1).unwrap();
                let value = |key: &str| criteria.split(key).nth(1)?.split(' ').next();
                let day = |key: &str| Date::parse(value(key)?, DAY).ok();
                let (since, before) = (day("SINCE "), day("BEFORE "));
                let (within, outside) = (value("UID ").map(uids_of), criteria.contains("NOT UID"));
                out.push_str("* SEARCH");
                for uid in &self.uids {
                    let received = self.received(*uid);
                    let mut keys = [
                        since.map(|since| received >= since),
                        before.map(|before| received < before),
                        within.as_ref().map(|set| set.contains(uid) != outside),
                    ]
                    .into_iter()
                    .flatten();
                    let matches = if criteria.starts_with("OR ") {
                        keys.any(|key| key)
                    } else {
                        keys.all(|key| key)
                    };
                    if matches {
                        write!(out, " {uid}").unwrap();
                    }
                }
                out.push_str("\r\n");
            }
            "UID" if command.contains("STORE") => {
                // Made, and its answer lost.
                let uid = words.nth(1).unwrap().parse().unwrap();
                self.changes.push(Change::Flagged(uid));
                return None;
            }
            "UID" if command.contains("CHANGEDSINCE") => {
                if self.deltas_dropped > 0 {
                    self.deltas_dropped -= 1;
                    return None;
                }
                let since = command.split("CHANGEDSINCE ").nth(1).unwrap();
                let since: usize = since.split_whitespace().next().unwrap().parse().unwrap();
                for (at, change) in self.changes.iter().enumerate().skip(since - 1) {
                    match change {
                        Change::Expunged(uid) => write!(out, "* VANISHED (EARLIER) {uid}\r\n"),
                        Change::Flagged(uid) => write!(
                            out,
                            "* {uid} FETCH (UID {uid} FLAGS (\\Flagged) MODSEQ ({}))\r\n",
                            at + 2,
                        ),
                    }
                    .unwrap();
                }
            }
            "UID" if command.contains("ENVELOPE") => {
                if self.drops_now() {
                    return None;
                }
                let asked = uids_of(words.nth(1).unwrap());
                let given = self.uids.difference(&self.withheld);
                for uid in given.filter(|uid| asked.contains(uid)) {
                    write!(
                        out,
                        "* {uid} FETCH (UID {uid} FLAGS ({}) \
                         INTERNALDATE \"{} 10:00:00 +0000\" RFC822.SIZE 20 \
                         ENVELOPE (NIL \"s{uid}\" NIL NIL NIL NIL NIL NIL NIL \"<m{uid}@h>\") \
                         BODY[HEADER.FIELDS (REFERENCES CONTENT-TYPE CONTENT-DISPOSITION)] \
                         \"\")\r\n",
                        self.flags(*uid),
                        self.received(*uid).format(DAY).unwrap(),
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
pub(crate) struct Account {
    pub(crate) id: AccountId,
    folder: Arc<Mutex<Folder>>,
    providers: Vec<Box<dyn Provider>>,
    pub(crate) engine: Engine,
}

impl Account {
    pub(crate) async fn holding(highest: u32) -> Self {
        Self::holding_old(highest, 0).await
    }

    /// The same, where the UIDs up to `old` came in January and the others in March.
    pub(crate) async fn holding_old(highest: u32, old: u32) -> Self {
        let folder = Arc::new(Mutex::new(Folder {
            uids: (1..=highest).collect(),
            uid_next: highest + 1,
            old,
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

    pub(crate) fn server(&self) -> std::sync::MutexGuard<'_, Folder> {
        self.folder.lock().unwrap()
    }

    /// One pass, two messages a request and a checkpoint after each; whether it ended.
    pub(crate) async fn sync(&self) -> bool {
        self.sync_with(StreamTuning::new(2, 0), &IgnoreCommits)
            .await
    }

    pub(crate) async fn sync_with(
        &self,
        tuning: StreamTuning,
        observer: &impl SyncObserver,
    ) -> bool {
        self.report_of(tuning, observer).await.is_ok()
    }

    pub(crate) async fn report_of(
        &self,
        tuning: StreamTuning,
        observer: &impl SyncObserver,
    ) -> MailSyncReport {
        self.engine
            .sync_mail(&self.providers, &self.id, tuning, observer)
            .await
    }

    /// Whether the folder's provider offers its mail as a feed.
    pub(crate) fn offers_a_feed(&self) -> bool {
        self.providers[0].mail_feed(&self.id).is_some()
    }

    /// The subjects stored, which name the UIDs.
    pub(crate) async fn held(&self) -> Vec<String> {
        let messages = self.engine.messages(&self.id).await.unwrap();
        let mut held: Vec<_> = messages
            .iter()
            .map(|message| message.envelope.subject.clone().unwrap_or_default())
            .collect();
        held.sort();
        held
    }

    /// One pass as [`sync`](Self::sync)'s over the mail since `from`.
    pub(crate) async fn sync_since(&self, from: SyncWindow) -> bool {
        let tuning = StreamTuning::new(2, 0).within(from);
        self.sync_with(tuning, &IgnoreCommits).await
    }

    /// Flags the message of `uid` over a connection that drops once the server has done it.
    pub(crate) async fn flag_and_lose_the_answer(&self, uid: u32) {
        let messages = self.engine.messages(&self.id).await.unwrap();
        let subject = format!("s{uid}");
        let message = messages
            .iter()
            .find(|message| message.envelope.subject.as_deref() == Some(&subject))
            .unwrap();
        let flag = MailEdit::set_flagged(message.id.key().clone(), true);
        let provider = &self.providers[0];
        let sent = self
            .engine
            .edit_mail(provider, &self.id, "flag", &flag)
            .await;
        assert!(sent.unwrap_err().may_have_applied());
    }

    /// The subjects of the messages shown flagged.
    pub(crate) async fn flagged(&self) -> Vec<String> {
        let messages = self.engine.messages(&self.id).await.unwrap();
        messages
            .iter()
            .filter(|message| message.has_system_keyword(SystemKeyword::Flagged))
            .map(|message| message.envelope.subject.clone().unwrap_or_default())
            .collect()
    }
}

/// The mail from the first of `month` on.
pub(crate) fn since(year: i32, month: u8) -> SyncWindow {
    SyncWindow::since(CalendarDate::new(year, month, 1).unwrap())
}
