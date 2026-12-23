//! A snapshot a host pulls, and the signal that tells it to: as one thing.
//!
//! The hazard this closes is an ordering one, and it is invisible in review. A host learns a
//! surface changed from [`AppObserver::surface_changed`] and then *pulls* the snapshot; if the
//! signal goes out before the snapshot is written, the host reads the previous one and paints
//! stale. Nothing then corrects it; there is no second signal coming, because as far as the core
//! is concerned it already told the host.
//!
//! While the field and the observer were separate, that ordering held only by everyone
//! remembering it, and the write was sometimes in a different file from the signal
//! (`live_mailbox.rs` rebuilt the mailbox snapshot; `sync_progress.rs` signalled it). Here the
//! observer is *inside* the cell, so [`publish`](Surfaced::publish) is the only way to store a
//! value and it always signals afterwards. There is no method that writes without signalling and
//! none that signals a value it has not stored: the pull, [`get`](Surfaced::get), signals
//! nothing at all.
//!
//! [`resignal`](Surfaced::resignal) is the deliberate exception, and it is safe by construction:
//! it sends the signal for a value that is *already* published, so there is nothing for it to be
//! ahead of. Two callers need it: a cold offline launch re-announcing an already-primed list, and
//! the calendar preferences, whose pull (`calendar_page`) recomputes from state written before the
//! call rather than from the stored snapshot.
//!
//! `cargo xtask check-surface-publish` keeps the door shut: it fails if a published surface is
//! signalled anywhere but here, or if one of these fields is declared as a bare `Mutex`.

use std::{
    collections::HashMap,
    hash::Hash,
    sync::{Arc, Mutex},
};

use crate::{AppObserver, Surface};

/// A snapshot the host pulls, its surface, and the observer to announce it on.
///
/// `T` is cloned out on every pull, so it is one of the view-model snapshot types; small,
/// owned, and cheap to hand across the FFI boundary.
pub(crate) struct Surfaced<T> {
    value: Mutex<T>,
    surface: Surface,
    observer: Arc<dyn AppObserver>,
}

impl<T> core::fmt::Debug for Surfaced<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // The value may hold the user's mail; the surface alone is enough to identify the cell.
        f.debug_struct("Surfaced")
            .field("surface", &self.surface)
            .finish_non_exhaustive()
    }
}

impl<T: Clone + Default> Surfaced<T> {
    /// An unpublished cell holding `T::default()`, bound to `surface` and `observer`.
    pub(crate) fn new(surface: Surface, observer: Arc<dyn AppObserver>) -> Self {
        Self {
            value: Mutex::new(T::default()),
            surface,
            observer,
        }
    }
}

impl<T: Clone> Surfaced<T> {
    /// Stores `value` and then announces it. The store happens first, always: a host that pulls
    /// the instant it is signalled gets this value and not the one before it.
    pub(crate) fn publish(&self, value: T) {
        *self.value.lock().expect("surfaced mutex poisoned") = value;
        self.observer.surface_changed(self.surface);
    }

    /// [`publish`](Self::publish), unless `allowed` says no; answers what it said. `allowed` runs
    /// under the lock, so of two values offered at once the one it lets through last stays. It
    /// must not read this cell, publish or wait.
    pub(crate) fn publish_if(&self, value: T, allowed: impl FnOnce() -> bool) -> bool {
        {
            let mut held = self.value.lock().expect("surfaced mutex poisoned");
            if !allowed() {
                return false;
            }
            *held = value;
        }
        self.observer.surface_changed(self.surface);
        true
    }

    /// The current value, for the host's pull.
    pub(crate) fn get(&self) -> T {
        self.value.lock().expect("surfaced mutex poisoned").clone()
    }

    /// Answers `read` from the current value without copying it, for a question about a
    /// snapshot that needs a small part of it. `read` runs under the lock, so it must not
    /// publish or wait.
    pub(crate) fn read<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        read(&self.value.lock().expect("surfaced mutex poisoned"))
    }

    /// Announces what is **already** published, without writing.
    ///
    /// For the two cases where the thing that went stale is not this snapshot: a cold offline
    /// launch whose primed list was signalled before the host had wired its observer, and a
    /// preference change whose pull recomputes from state written before this call. It cannot
    /// reintroduce the ordering bug; there is no new value for the signal to run ahead of.
    pub(crate) fn resignal(&self) {
        self.observer.surface_changed(self.surface);
    }
}

/// Several snapshots of one kind, one per reader, behind a single surface.
///
/// The reading body is the only surface with more than one viewer: beside the pane, a desktop
/// opens a message in a window of its own (`docs/reading-window.md`). It lives here rather than as
/// a map beside the observer so that [`Surfaced`]'s rule still holds over it: every store
/// completes before the signal announcing it, and no signal can be raised without a store.
pub(crate) struct SurfacedMap<K, V> {
    values: Mutex<HashMap<K, V>>,
    surface: Surface,
    observer: Arc<dyn AppObserver>,
}

impl<K, V> core::fmt::Debug for SurfacedMap<K, V> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // The values hold the user's mail; the surface alone identifies the cell.
        f.debug_struct("SurfacedMap")
            .field("surface", &self.surface)
            .finish_non_exhaustive()
    }
}

impl<K: Eq + Hash, V: Clone + Default> SurfacedMap<K, V> {
    /// An empty cell bound to `surface` and `observer`.
    pub(crate) fn new(surface: Surface, observer: Arc<dyn AppObserver>) -> Self {
        Self {
            values: Mutex::new(HashMap::new()),
            surface,
            observer,
        }
    }

    /// Opens `key`'s slot, so what is published for it has somewhere to land. A slot already open
    /// keeps what it holds, so re-opening a reader never blanks it mid-read.
    pub(crate) fn open(&self, key: K) {
        self.values
            .lock()
            .expect("surfaced-map mutex poisoned")
            .entry(key)
            .or_default();
    }

    /// Stores `value` in `key`'s **open** slot and then announces it.
    ///
    /// A reader whose slot is not open takes nothing and announces nothing, which is what closing
    /// one mid-open has to mean: a window can go while its fetch is still out, and the body that
    /// arrives afterwards belongs to nobody. Without that, the store outlives every reader of it.
    pub(crate) fn publish(&self, key: &K, value: V) {
        {
            let mut values = self.values.lock().expect("surfaced-map mutex poisoned");
            let Some(slot) = values.get_mut(key) else {
                return;
            };
            *slot = value;
        }
        self.observer.surface_changed(self.surface);
    }

    /// `key`'s current value, or the default when nothing has been published for it.
    ///
    /// A reader that has published nothing and one that has since been closed read alike, which
    /// is what a host wants of both: a window that goes away while its open is still in flight
    /// must not leave a body behind for the next pull to render.
    pub(crate) fn get(&self, key: &K) -> V {
        self.values
            .lock()
            .expect("surfaced-map mutex poisoned")
            .get(key)
            .cloned()
            .unwrap_or_default()
    }

    /// Forgets `key`'s snapshot, signalling nothing: the reader it belonged to is gone. A body is
    /// the largest thing the core holds per viewer, so it is dropped rather than left to the end
    /// of the session.
    pub(crate) fn close(&self, key: &K) {
        self.values
            .lock()
            .expect("surfaced-map mutex poisoned")
            .remove(key);
    }

    /// Announces what is **already** held, without writing: for a reader whose view is drawn
    /// from the body plus state the snapshot does not carry (whether an account offers rules),
    /// and that state was written before this call.
    pub(crate) fn resignal(&self) {
        self.observer.surface_changed(self.surface);
    }

    /// Changes the value held by every reader whose current one satisfies `showing`, then
    /// announces once if any changed.
    ///
    /// For something about a body that moved without the body being fetched again: the labels on
    /// the message a reader shows.
    pub(crate) fn update_where(&self, showing: impl Fn(&V) -> bool, change: impl Fn(&mut V)) {
        let mut touched = false;
        {
            let mut values = self.values.lock().expect("surfaced-map mutex poisoned");
            for held in values.values_mut().filter(|held| showing(held)) {
                change(held);
                touched = true;
            }
        }
        if touched {
            self.observer.surface_changed(self.surface);
        }
    }

    /// Replaces the value held by every reader whose current one satisfies `showing`, then
    /// announces the lot once.
    ///
    /// For a body that changed underneath its readers rather than one a reader asked for:
    /// answering an invitation rewrites that message's card, and a window showing it has to say
    /// what the pane says.
    pub(crate) fn republish_where(&self, showing: impl Fn(&V) -> bool, value: &V) {
        {
            let mut values = self.values.lock().expect("surfaced-map mutex poisoned");
            for held in values.values_mut() {
                if showing(held) {
                    *held = value.clone();
                }
            }
        }
        self.observer.surface_changed(self.surface);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use super::{Surfaced, SurfacedMap};
    use crate::{AppObserver, Surface};

    /// An observer that pulls the cell the moment it is signalled, which is exactly what a host
    /// does, and the only way to catch a signal that ran ahead of its write.
    struct PullsOnSignal {
        cell: Mutex<Option<Arc<Surfaced<String>>>>,
        seen: Mutex<Vec<String>>,
        surfaces: Mutex<Vec<Surface>>,
    }

    impl PullsOnSignal {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                cell: Mutex::new(None),
                seen: Mutex::new(Vec::new()),
                surfaces: Mutex::new(Vec::new()),
            })
        }
    }

    impl AppObserver for PullsOnSignal {
        fn surface_changed(&self, surface: Surface) {
            self.surfaces.lock().unwrap().push(surface);
            let cell = self.cell.lock().unwrap().clone();
            if let Some(cell) = cell {
                self.seen.lock().unwrap().push(cell.get());
            }
        }
    }

    fn wired() -> (Arc<Surfaced<String>>, Arc<PullsOnSignal>) {
        let observer = PullsOnSignal::new();
        let cell = Arc::new(Surfaced {
            value: Mutex::new(String::new()),
            surface: Surface::MailboxList,
            observer: observer.clone(),
        });
        *observer.cell.lock().unwrap() = Some(Arc::clone(&cell));
        (cell, observer)
    }

    #[test]
    fn a_published_value_is_readable_at_the_moment_it_is_signalled() {
        // The whole point. A host that pulls inside `surface_changed` must see the new value; if
        // the signal were sent first, this would read the empty string.
        let (cell, observer) = wired();
        cell.publish("first".to_owned());
        cell.publish("second".to_owned());
        assert_eq!(
            *observer.seen.lock().unwrap(),
            vec!["first".to_owned(), "second".to_owned()]
        );
    }

    #[test]
    fn every_signal_carries_the_cells_own_surface() {
        let (cell, observer) = wired();
        cell.publish("x".to_owned());
        cell.resignal();
        assert_eq!(
            *observer.surfaces.lock().unwrap(),
            vec![Surface::MailboxList; 2],
            "a cell cannot be made to announce a surface it does not own"
        );
    }

    #[test]
    fn resignal_repeats_the_published_value_and_writes_nothing() {
        let (cell, observer) = wired();
        cell.publish("only".to_owned());
        cell.resignal();
        assert_eq!(cell.get(), "only");
        assert_eq!(
            *observer.seen.lock().unwrap(),
            vec!["only".to_owned(), "only".to_owned()],
            "a re-signal repeats what is published rather than announcing something new"
        );
    }

    #[test]
    fn a_pull_never_signals() {
        // `get` is the host's read path and runs on every pull; if it signalled, a host that
        // reads on signal would loop forever.
        let (cell, observer) = wired();
        cell.publish("x".to_owned());
        let before = observer.surfaces.lock().unwrap().len();
        for _ in 0..5 {
            let _ = cell.get();
        }
        assert_eq!(observer.surfaces.lock().unwrap().len(), before);
    }

    #[test]
    fn concurrent_publishers_each_signal_exactly_once() {
        let (cell, observer) = wired();
        let count = Arc::new(AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for index in 0..8 {
                let (cell, count) = (Arc::clone(&cell), Arc::clone(&count));
                scope.spawn(move || {
                    cell.publish(format!("v{index}"));
                    count.fetch_add(1, Ordering::SeqCst);
                });
            }
        });
        assert_eq!(count.load(Ordering::SeqCst), 8);
        assert_eq!(observer.surfaces.lock().unwrap().len(), 8);
        // Whichever won, the last value seen by the observer is a real published one, never a
        // half-written or empty cell.
        assert!(
            observer
                .seen
                .lock()
                .unwrap()
                .iter()
                .all(|seen| seen.starts_with('v'))
        );
    }

    /// A counting observer, for the keyed cell: what matters there is which keys were written
    /// and how many signals it took, not what a pull returned mid-write.
    struct Counting(Mutex<usize>);

    impl AppObserver for Counting {
        fn surface_changed(&self, _surface: Surface) {
            *self.0.lock().unwrap() += 1;
        }
    }

    fn keyed() -> (SurfacedMap<&'static str, String>, Arc<Counting>) {
        let observer = Arc::new(Counting(Mutex::new(0)));
        (
            SurfacedMap::new(
                Surface::Reading,
                Arc::clone(&observer) as Arc<dyn AppObserver>,
            ),
            observer,
        )
    }

    /// Opens `key`'s slot and publishes into it, which is the order every reader arrives in.
    fn open_with(cell: &SurfacedMap<&'static str, String>, key: &'static str, value: &str) {
        cell.open(key);
        cell.publish(&key, value.to_owned());
    }

    #[test]
    fn each_key_holds_its_own_value_and_an_unwritten_one_is_the_default() {
        let (cell, _) = keyed();
        open_with(&cell, "pane", "first");
        open_with(&cell, "w1", "second");
        assert_eq!(cell.get(&"pane"), "first");
        assert_eq!(cell.get(&"w1"), "second");
        assert_eq!(
            cell.get(&"never-opened"),
            "",
            "an unwritten key reads as the default, never as another key's value"
        );
    }

    #[test]
    fn closing_a_key_frees_it_and_leaves_the_others() {
        let (cell, observer) = keyed();
        open_with(&cell, "pane", "first");
        open_with(&cell, "w1", "second");
        let signals = *observer.0.lock().unwrap();

        cell.close(&"w1");

        assert_eq!(cell.get(&"w1"), "");
        assert_eq!(cell.get(&"pane"), "first");
        assert_eq!(
            *observer.0.lock().unwrap(),
            signals,
            "a close announces nothing: the reader it belonged to is gone"
        );
    }

    #[test]
    fn a_republish_rewrites_only_the_keys_that_match_and_signals_once() {
        // The invitation case: an answer rewrites the card for every reader that was showing
        // that message, and must leave a reader on a different one exactly as it was.
        let (cell, observer) = keyed();
        open_with(&cell, "pane", "invitation");
        open_with(&cell, "w1", "invitation");
        open_with(&cell, "w2", "something else");
        let signals = *observer.0.lock().unwrap();

        cell.republish_where(
            |held| held == "invitation",
            &"invitation, answered".to_owned(),
        );

        assert_eq!(cell.get(&"pane"), "invitation, answered");
        assert_eq!(cell.get(&"w1"), "invitation, answered");
        assert_eq!(
            cell.get(&"w2"),
            "something else",
            "a reader on another message keeps what it had"
        );
        assert_eq!(
            *observer.0.lock().unwrap(),
            signals + 1,
            "one signal for the lot, however many readers it touched"
        );
    }

    #[test]
    fn a_publish_into_a_closed_slot_lands_nowhere() {
        // A window closed while its fetch is still out: the body arrives for a reader that has
        // gone, and re-filling the slot would hold it for the rest of the session with nobody
        // left to pull it.
        let (cell, observer) = keyed();
        cell.open("w1");
        cell.close(&"w1");
        let signals = *observer.0.lock().unwrap();

        cell.publish(&"w1", "the body that arrived too late".to_owned());

        assert_eq!(cell.get(&"w1"), "");
        assert_eq!(
            *observer.0.lock().unwrap(),
            signals,
            "nothing was stored, so there is nothing to announce"
        );
    }
}
