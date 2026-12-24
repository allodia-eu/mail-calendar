//! What the sync keeps after a listing's connection died partway and the listing was made again:
//! the messages the attempt that ended lists, and no message only an earlier one saw.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use engine_api::Engine;
use engine_core::sync::SyncState;
use engine_provider::{EmailChunk, EmailStream, ProviderError};

use super::synced::{Serves, held, message, sync};

/// What the server holds, and the message it loses as the connection of each listing to come
/// dies.
struct Server {
    mail: Mutex<Vec<&'static str>>,
    dies_with: Mutex<VecDeque<&'static str>>,
    /// Whether the next pass from a cursor is answered by a listing.
    forgetful: AtomicBool,
}

impl Server {
    fn holding(mail: &[&'static str]) -> Arc<Self> {
        Arc::new(Self {
            mail: Mutex::new(mail.to_vec()),
            dies_with: Mutex::default(),
            forgetful: AtomicBool::new(false),
        })
    }

    /// The next listing not yet told to dies after its first page, and `lost` is destroyed before
    /// the one after it.
    fn die_with(&self, lost: &'static str) {
        self.dies_with.lock().unwrap().push_back(lost);
    }
}

impl Serves for Server {
    /// One listing, a message a page, as Microsoft 365 answers a folder read without a cursor.
    /// A pass from a cursor finds nothing changed: no listing's cursor tells of a message
    /// destroyed before that listing began.
    fn pass(self: Arc<Self>, cursor: Option<&SyncState>) -> EmailStream<'static> {
        let listing = cursor.is_none() || self.forgetful.swap(false, Ordering::SeqCst);
        Box::pin(async_stream::try_stream! {
            if !listing {
                let same = SyncState::new("listed");
                yield EmailChunk::additive(Vec::new(), Vec::new(), None, same);
                return;
            }
            let listed = self.mail.lock().unwrap().clone();
            for id in listed {
                let present = vec![message(id).id.key().clone()];
                yield EmailChunk::reconcile_page(vec![message(id)], present, None);
                let lost = self.dies_with.lock().unwrap().pop_front();
                if let Some(lost) = lost {
                    self.mail.lock().unwrap().retain(|held| *held != lost);
                    Err(ProviderError::retryable("connection reset"))?;
                }
            }
            yield EmailChunk::reconcile_last(Vec::new(), Vec::new(), None, SyncState::new("listed"));
        })
    }
}

/// The first attempt lists `destroyed` and dies; the server then loses it, so the second does not
/// list it. No later pass would say that it is gone, so it must not be counted as present.
#[tokio::test]
async fn a_message_destroyed_between_two_attempts_at_a_listing_is_not_kept() {
    let engine = Engine::open_in_memory().unwrap();
    let server = Server::holding(&["destroyed", "kept-1", "kept-2"]);
    server.die_with("destroyed");

    assert!(sync(&engine, &server).await);
    assert_eq!(held(&engine).await, ["kept-1", "kept-2"]);

    assert!(sync(&engine, &server).await);
    assert_eq!(held(&engine).await, ["kept-1", "kept-2"]);
}

/// The keys held back go down with a pass whose second attempt dies too: it removes nothing, and
/// the next pass, which lists from the top, removes what neither attempt could settle.
#[tokio::test]
async fn a_listing_cut_off_twice_concludes_nothing_and_the_next_one_does() {
    let engine = Engine::open_in_memory().unwrap();
    let server = Server::holding(&["a", "b", "c", "d"]);
    server.die_with("a");
    server.die_with("b");

    assert!(!sync(&engine, &server).await);
    assert_eq!(held(&engine).await, ["a", "b"]);

    assert!(sync(&engine, &server).await);
    assert_eq!(held(&engine).await, ["c", "d"]);
}

/// The server cannot continue from the cursor, so the first attempt lists; by the second it can,
/// and names nothing of `new`, which came and went since. The listing the first attempt began is
/// what the pass ends on.
#[tokio::test]
async fn a_listing_made_again_is_a_listing_though_the_server_could_answer_a_delta() {
    let engine = Engine::open_in_memory().unwrap();
    let server = Server::holding(&["kept"]);
    assert!(sync(&engine, &server).await);

    server.mail.lock().unwrap().insert(0, "new");
    server.forgetful.store(true, Ordering::SeqCst);
    server.die_with("new");

    assert!(sync(&engine, &server).await);
    assert_eq!(held(&engine).await, ["kept"]);
}
