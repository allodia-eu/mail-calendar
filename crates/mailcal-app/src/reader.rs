//! Who a reading-view snapshot is **for**.
//!
//! Most surfaces have one viewer, so one slot holds their snapshot. The reading body does not: a
//! desktop opens a message in a window of its own beside the pane, and the two show different
//! messages (`docs/reading-window.md`). So a body is stored per reader, and every reader is
//! opened through the same path: a window inherits the mark-read, the dial-wait retry and the
//! pending threshold rather than restating any of them.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use engine_api::RawMime;
use mailcal_viewmodel::ReadingSnapshot;

use crate::{AppObserver, Surface, surfaced::SurfacedMap};

/// One viewer of a message body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ReaderId {
    /// The reading pane, or the reading screen a phone pushes: the one viewer every client has.
    Pane,
    /// A detached reading window, named by the host, which mints one id per window and keeps it
    /// for as long as the window lives. The pane is a separate variant rather than a reserved
    /// name, so no host string can reach it.
    Window(String),
}

/// Every reader's body, and the bytes of each window showing a message file
/// (`crate::message_file`), held together so that closing a window frees both.
pub(crate) struct Readers {
    bodies: SurfacedMap<ReaderId, ReadingSnapshot>,
    /// A message file's bytes, by window: what its attachments are decoded from.
    files: Mutex<HashMap<String, Arc<RawMime>>>,
}

impl core::fmt::Debug for Readers {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // The bodies and the files are the user's mail.
        f.debug_struct("Readers").finish_non_exhaustive()
    }
}

impl Readers {
    pub(crate) fn new(observer: Arc<dyn AppObserver>) -> Self {
        Self {
            bodies: SurfacedMap::new(Surface::Reading, observer),
            files: Mutex::new(HashMap::new()),
        }
    }

    /// Opens `reader`'s slot for a mailbox message. A window that showed a file before lets go of
    /// its bytes: they belong to the message it no longer shows.
    pub(crate) fn open(&self, reader: ReaderId) {
        if let ReaderId::Window(window) = &reader {
            self.files_lock().remove(window);
        }
        self.bodies.open(reader);
    }

    /// Opens `window` on a message file: keeps its bytes and publishes its body.
    pub(crate) fn open_file(&self, window: String, raw: RawMime, snapshot: ReadingSnapshot) {
        let reader = ReaderId::Window(window.clone());
        self.bodies.open(reader.clone());
        self.files_lock().insert(window, Arc::new(raw));
        self.bodies.publish(&reader, snapshot);
    }

    /// The bytes of the message file `window` shows; `None` when it shows none, or has closed.
    pub(crate) fn file(&self, window: &str) -> Option<Arc<RawMime>> {
        self.files_lock().get(window).cloned()
    }

    pub(crate) fn publish(&self, reader: &ReaderId, snapshot: ReadingSnapshot) {
        self.bodies.publish(reader, snapshot);
    }

    pub(crate) fn get(&self, reader: &ReaderId) -> ReadingSnapshot {
        self.bodies.get(reader)
    }

    /// Forgets `reader`'s body, and a window's file bytes with it.
    pub(crate) fn close(&self, reader: &ReaderId) {
        if let ReaderId::Window(window) = reader {
            self.files_lock().remove(window);
        }
        self.bodies.close(reader);
    }

    /// Re-publishes `snapshot` to every reader whose body passes `showing`.
    pub(crate) fn republish_where(
        &self,
        showing: impl Fn(&ReadingSnapshot) -> bool,
        snapshot: &ReadingSnapshot,
    ) {
        self.bodies.republish_where(showing, snapshot);
    }

    /// Changes, in place, the body of every reader whose body passes `showing`.
    pub(crate) fn update_where(
        &self,
        showing: impl Fn(&ReadingSnapshot) -> bool,
        change: impl Fn(&mut ReadingSnapshot),
    ) {
        self.bodies.update_where(showing, change);
    }

    pub(crate) fn resignal(&self) {
        self.bodies.resignal();
    }

    fn files_lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<RawMime>>> {
        self.files.lock().expect("reading-files mutex poisoned")
    }
}
