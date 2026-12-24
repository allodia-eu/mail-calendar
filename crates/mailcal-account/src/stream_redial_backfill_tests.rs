//! What the sync keeps after the connection of an IMAP backfill died partway and the pass was
//! made again: a backfill checkpoints as it goes, so the attempt after a checkpoint goes on from
//! it rather than from where the pass began.

use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Arc, Mutex},
};

use engine_api::Engine;
use engine_core::sync::SyncState;
use engine_provider::{EmailChunk, EmailStream, ListedAfter, ProviderError};

use super::synced::{Serves, held, message, sync};

/// How many messages a group holds, each in a chunk of its own.
const GROUP: usize = 2;

/// Where a connection dies: after so many chunks, with a message expunged before the next one.
type Death = (usize, Option<u32>);

/// A mailbox on a server with QRESYNC (RFC 7162), read as the engine's IMAP adapter reads it.
///
/// A cursor is the mod-sequence the backfill began at, and while it runs the lowest UID read. A
/// backfill reads down from the highest UID, a group at a time, and each group ends on a
/// checkpoint. One read whole ends on every key it saw; one resumed ends without. A pass from a
/// finished cursor names what was expunged after its mod-sequence, and nothing expunged before.
struct Mailbox {
    mail: Mutex<BTreeSet<u32>>,
    expunged: Mutex<Vec<u32>>,
    dies: Mutex<VecDeque<Death>>,
    asked: Mutex<Vec<String>>,
}

impl Mailbox {
    fn holding(uids: impl IntoIterator<Item = u32>) -> Arc<Self> {
        Arc::new(Self {
            mail: Mutex::new(uids.into_iter().collect()),
            expunged: Mutex::default(),
            dies: Mutex::default(),
            asked: Mutex::default(),
        })
    }

    /// The next connection not yet told to dies after `chunks`, and `expunged` goes with it.
    fn die_after(&self, chunks: usize, expunged: Option<u32>) {
        self.dies.lock().unwrap().push_back((chunks, expunged));
    }

    fn expunge(&self, uid: u32) {
        self.mail.lock().unwrap().remove(&uid);
        self.expunged.lock().unwrap().push(uid);
    }

    /// The cursor each connection was asked from, `new` for none.
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    /// Every chunk of a pass from `cursor` whose connection lives.
    fn chunks(&self, cursor: Option<&SyncState>) -> Vec<EmailChunk> {
        let mail = self.mail.lock().unwrap().clone();
        let expunged = self.expunged.lock().unwrap().clone();
        let id = |uid: &u32| message(&uid.to_string());
        let key = |uid: &u32| id(uid).id.key().clone();
        let (modseq, low) = match cursor.map(|state| state.as_str().split_once(':').unwrap()) {
            None => (expunged.len(), None),
            Some((modseq, "")) => {
                let since: usize = modseq.parse().unwrap();
                let vanished = expunged[since..].iter().map(key).collect();
                let now = SyncState::new(format!("{}:", expunged.len()));
                return vec![EmailChunk::additive(Vec::new(), vanished, None, now)];
            }
            Some((modseq, low)) => (modseq.parse().unwrap(), Some(low.parse::<u32>().unwrap())),
        };
        let unread: Vec<u32> = mail
            .range(..low.unwrap_or(u32::MAX))
            .rev()
            .copied()
            .collect();
        let mut chunks = Vec::new();
        for group in unread.chunks(GROUP) {
            for uid in group {
                chunks.push(EmailChunk::additive_held(vec![id(uid)], Vec::new(), None));
            }
            let lowest = group.last().unwrap();
            let checkpoint = SyncState::new(format!("{modseq}:{lowest}"));
            chunks.last_mut().unwrap().advance_to = Some(checkpoint);
        }
        let last = chunks.pop().map_or_default(|chunk| chunk.changed);
        let done = SyncState::new(format!("{modseq}:"));
        chunks.push(match low {
            None => EmailChunk::reconcile_last(last, unread.iter().map(key).collect(), None, done),
            Some(_) => EmailChunk::additive(last, Vec::new(), None, done)
                .with_unproven(ListedAfter::NoCheckpoint),
        });
        chunks
    }
}

impl Serves for Mailbox {
    fn pass(self: Arc<Self>, cursor: Option<&SyncState>) -> EmailStream<'static> {
        let from = cursor.map_or("new", SyncState::as_str).to_owned();
        self.asked.lock().unwrap().push(from);
        let chunks = self.chunks(cursor);
        let death = self.dies.lock().unwrap().pop_front();
        Box::pin(async_stream::try_stream! {
            for (sent, chunk) in chunks.into_iter().enumerate() {
                if let Some((after, expunged)) = death && after == sent {
                    if let Some(uid) = expunged {
                        self.expunge(uid);
                    }
                    Err(ProviderError::retryable("connection reset"))?;
                }
                yield chunk;
            }
        })
    }
}

/// The first attempt stores message 8 and a checkpoint, 8 is expunged and the connection dies;
/// the second attempt stores a checkpoint of its own and dies too. Every checkpoint must keep the
/// mod-sequence from before the expunge, or no later pass names 8.
#[tokio::test]
async fn a_message_expunged_before_a_backfill_was_cut_off_twice_does_not_stay() {
    let engine = Engine::open_in_memory().unwrap();
    let mailbox = Mailbox::holding(1..=8);
    mailbox.die_after(4, Some(8));
    mailbox.die_after(2, None);

    assert!(!sync(&engine, &mailbox).await);
    assert!(sync(&engine, &mailbox).await);
    assert!(sync(&engine, &mailbox).await);

    assert_eq!(held(&engine).await, ["1", "2", "3", "4", "5", "6", "7"]);
    assert_eq!(mailbox.asked(), ["new", "0:5", "0:3", "0:"]);
}

/// The attempt that goes on from a checkpoint reads the rest alone, so the pass removes nothing,
/// neither what the first attempt read nor what was expunged; the next pass names that.
#[tokio::test]
async fn a_backfill_that_goes_on_from_a_checkpoint_keeps_what_was_read_before_it() {
    let engine = Engine::open_in_memory().unwrap();
    let mailbox = Mailbox::holding(1..=6);
    mailbox.die_after(3, Some(6));

    assert!(sync(&engine, &mailbox).await);
    assert_eq!(held(&engine).await, ["1", "2", "3", "4", "5", "6"]);
    assert_eq!(mailbox.asked(), ["new", "0:5"]);

    assert!(sync(&engine, &mailbox).await);
    assert_eq!(held(&engine).await, ["1", "2", "3", "4", "5"]);
}

/// With no checkpoint handed on, the backfill is read again whole and ends on every key it saw,
/// which removes a message the first attempt stored and that was expunged before the second.
#[tokio::test]
async fn a_backfill_cut_off_before_its_first_checkpoint_is_read_again_whole() {
    let engine = Engine::open_in_memory().unwrap();
    let mailbox = Mailbox::holding(1..=6);
    mailbox.die_after(1, Some(6));

    assert!(sync(&engine, &mailbox).await);

    assert_eq!(held(&engine).await, ["1", "2", "3", "4", "5"]);
    assert_eq!(mailbox.asked(), ["new", "new"]);
}
