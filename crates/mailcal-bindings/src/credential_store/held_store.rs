//! A credential store whose writes a test can hold, to put one inside another.

use std::{
    collections::BTreeMap,
    sync::{Arc, Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};

use super::{AccountCredentialStore, CredentialStoreError};
use crate::{
    LogLevel, MailcalApp,
    tests::{ChannelObserver, NullLogger, temp_data_dir},
};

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

    /// What the next launch would read for `id`.
    pub(crate) fn stored(&self, id: &str) -> Option<String> {
        self.state.lock().unwrap().stored.get(id).cloned()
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

    fn arm(&self, id: &str) {
        self.state.lock().unwrap().armed = Some(id.to_owned());
    }

    fn release(&self, refuse: bool) {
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
        Err(CredentialStoreError::Store("locked".to_owned()))
    }
}

impl AccountCredentialStore for HeldStore {
    fn persist(&self, id: String, config_toml: String) -> Result<(), CredentialStoreError> {
        let mut state = self.state.lock().unwrap();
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

/// The app, booted from `configs` over `store`.
pub(crate) fn app(name: &str, store: &Arc<HeldStore>, configs: Vec<String>) -> Arc<MailcalApp> {
    let (tx, _rx) = mpsc::channel();
    MailcalApp::new_accounts(
        Box::new(ChannelObserver { tx }),
        Box::new(NullLogger),
        LogLevel::Info,
        configs,
        temp_data_dir(name).to_string_lossy().into_owned(),
        "Etc/UTC".to_owned(),
        crate::analytics::test_device(),
        Box::new(store.handle()),
    )
    .expect("the app boots")
}
