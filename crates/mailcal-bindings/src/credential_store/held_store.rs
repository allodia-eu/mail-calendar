//! A credential store whose writes a test can hold, to put one inside another.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use super::{AccountCredentialStore, CredentialStoreError};
use crate::{
    LogLevel, MailcalApp,
    tests::{ChannelObserver, NullLogger, temp_data_dir},
};

/// The waits of [`CredentialWrites::keep_trying`](super::CredentialWrites::keep_trying): real ones,
/// until a test stops them and ends each itself.
pub(crate) struct Clock {
    stopped: AtomicBool,
    ended: tokio::sync::Semaphore,
    asked: Mutex<Vec<Duration>>,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            stopped: AtomicBool::new(false),
            ended: tokio::sync::Semaphore::new(0),
            asked: Mutex::default(),
        }
    }
}

impl Clock {
    /// Has no wait end by itself any more. Before the store first refuses anything.
    pub(crate) fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }

    /// Ends one wait, the one under way or the next.
    pub(crate) fn end_a_wait(&self) {
        self.ended.add_permits(1);
    }

    /// Every wait begun since the clock was stopped.
    pub(crate) fn asked(&self) -> Vec<Duration> {
        self.asked.lock().unwrap().clone()
    }

    /// Waits until the test ends the wait; `false` at once while the clock runs.
    pub(super) async fn pause(&self, wait: Duration) -> bool {
        if !self.stopped.load(Ordering::SeqCst) {
            return false;
        }
        self.asked.lock().unwrap().push(wait);
        self.ended.acquire().await.expect("never closed").forget();
        true
    }
}

/// How long a held write waits before the test is broken rather than slow.
const LIMIT: Duration = Duration::from_secs(20);

/// Keeps the last document stored for each account, as a platform's store does.
#[derive(Default)]
pub(crate) struct HeldStore {
    state: Mutex<State>,
    moved: Condvar,
}

#[derive(Default)]
struct State {
    stored: BTreeMap<String, String>,
    /// The account whose next write is held.
    armed: Option<String>,
    /// Whether a write is held now.
    holding: bool,
    /// What the held write is let go with.
    refuse: bool,
    /// How many writes and erases to come are refused.
    refusals: usize,
    /// How many of those a person declines.
    declines: usize,
    /// How many writes there have been, refused ones included.
    writes: usize,
}

impl HeldStore {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// The same store, for a constructor that takes one of its own.
    pub(crate) fn handle(self: &Arc<Self>) -> HeldStoreHandle {
        HeldStoreHandle(Arc::clone(self))
    }

    /// Refuses the next `times` writes and erases.
    pub(crate) fn refuse_next(&self, times: usize) {
        self.state.lock().unwrap().refusals = times;
    }

    /// Has a person decline the next `times` writes and erases.
    pub(crate) fn decline_next(&self, times: usize) {
        let mut state = self.state.lock().unwrap();
        state.refusals = times;
        state.declines = times;
    }

    /// How often the store was asked to store something.
    pub(crate) fn writes(&self) -> usize {
        self.state.lock().unwrap().writes
    }

    /// Whether a write is held now.
    pub(crate) fn holds_a_write(&self) -> bool {
        self.state.lock().unwrap().holding
    }

    /// What the next launch would read for `id`.
    pub(crate) fn stored(&self, id: &str) -> Option<String> {
        self.state.lock().unwrap().stored.get(id).cloned()
    }

    /// Has `document` stored for `id` without the core having had it, as one is that a launch could
    /// not read.
    pub(crate) fn put(&self, id: &str, document: &str) {
        let mut state = self.state.lock().unwrap();
        state.stored.insert(id.to_owned(), document.to_owned());
    }

    /// Removes everything, past the core, as a host does for a person who asked for it.
    pub(crate) fn remove_everything(&self) {
        self.state.lock().unwrap().stored.clear();
    }

    /// Runs `change` and holds its write of `id`; runs each of `during` until its own write of
    /// `id` waits for the held one, lets that go and holds the next. The held write is refused at
    /// the end if `refuse` says so. `app` is one the change or a step runs in.
    pub(crate) fn race(
        &self,
        app: &MailcalApp,
        id: &str,
        change: impl FnOnce() + Send,
        during: Vec<Box<dyn FnOnce() + Send + '_>>,
        refuse: bool,
    ) {
        let accounts = app.registry.accounts();
        std::thread::scope(|scope| {
            self.arm(id);
            let change = scope.spawn(change);
            let mut waiting = Vec::new();
            for step in during {
                assert!(self.wait_for_a_held_write(), "no write of {id} was held");
                let waited = accounts.waited(id);
                let step = scope.spawn(step);
                let limit = Instant::now() + LIMIT;
                while accounts.waited(id) == waited {
                    assert!(
                        Instant::now() < limit,
                        "a write of {id} did not wait its turn"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
                waiting.push(step);
                self.arm(id);
                self.release(refuse);
            }
            // The last write armed for is let through, held or not.
            while !change.is_finished() || waiting.iter().any(|step| !step.is_finished()) {
                let mut state = self.state.lock().unwrap();
                state.armed = None;
                if state.holding {
                    state.holding = false;
                    self.moved.notify_all();
                }
                drop(state);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
    }

    /// Has the next write of `id` wait until it is let go.
    pub(crate) fn arm(&self, id: &str) {
        self.state.lock().unwrap().armed = Some(id.to_owned());
    }

    /// Lets the held write go, refused if `refuse` says so.
    pub(crate) fn release(&self, refuse: bool) {
        let mut state = self.state.lock().unwrap();
        state.holding = false;
        state.refuse = refuse;
        self.moved.notify_all();
    }

    fn wait_for_a_held_write(&self) -> bool {
        let state = self.state.lock().unwrap();
        let (state, _) = self
            .moved
            .wait_timeout_while(state, LIMIT, |state| !state.holding)
            .unwrap();
        state.holding
    }
}

impl State {
    fn refused(&mut self) -> Result<(), CredentialStoreError> {
        if self.refusals == 0 {
            return Ok(());
        }
        self.refusals -= 1;
        if self.declines > 0 {
            self.declines -= 1;
            return Err(CredentialStoreError::Declined("cancelled".to_owned()));
        }
        Err(CredentialStoreError::Store("locked".to_owned()))
    }
}

impl AccountCredentialStore for HeldStore {
    fn persist(&self, id: String, config_toml: String) -> Result<(), CredentialStoreError> {
        let mut state = self.state.lock().unwrap();
        state.writes += 1;
        state.refused()?;
        if state.armed.as_deref() == Some(id.as_str()) {
            state.armed = None;
            state.holding = true;
            self.moved.notify_all();
            let (released, timeout) = self
                .moved
                .wait_timeout_while(state, LIMIT, |state| state.holding)
                .unwrap();
            assert!(!timeout.timed_out(), "a held write was never let go");
            state = released;
            if std::mem::take(&mut state.refuse) {
                return Err(CredentialStoreError::Store("locked".to_owned()));
            }
        }
        state.stored.insert(id, config_toml);
        Ok(())
    }

    fn delete(&self, id: String) -> Result<(), CredentialStoreError> {
        let mut state = self.state.lock().unwrap();
        state.refused()?;
        state.stored.remove(&id);
        Ok(())
    }
}

/// [`HeldStore`] as a constructor's own store.
pub(crate) struct HeldStoreHandle(Arc<HeldStore>);

impl AccountCredentialStore for HeldStoreHandle {
    fn persist(&self, id: String, config_toml: String) -> Result<(), CredentialStoreError> {
        self.0.persist(id, config_toml)
    }

    fn delete(&self, id: String) -> Result<(), CredentialStoreError> {
        self.0.delete(id)
    }
}

/// The app, booted from `configs` over `store`, with its [`Clock`] stopped.
pub(crate) fn app(name: &str, store: &Arc<HeldStore>, configs: Vec<String>) -> Arc<MailcalApp> {
    app_in(&temp_data_dir(name), store, configs)
}

/// [`app`] over a data directory of the test's choice.
pub(crate) fn app_in(
    data_dir: &std::path::Path,
    store: &Arc<HeldStore>,
    configs: Vec<String>,
) -> Arc<MailcalApp> {
    let (tx, _rx) = mpsc::channel();
    let app = MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        configs,
        data_dir.to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(store.handle()),
    )
    .expect("the app boots");
    app.credential_store.clock.stop();
    app
}
