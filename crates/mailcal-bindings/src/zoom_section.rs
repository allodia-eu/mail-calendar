//! Settings → Videoconferencing's Zoom section (`docs/conferencing.md` rule 17, `docs/waiting.md`):
//! the Zoom accounts connected, Connect Zoom, the sign-in out in the browser and what the last
//! sign-in or disconnect came to.

use std::{
    collections::{BTreeMap, HashSet},
    sync::Mutex,
};

use mailcal_viewmodel::calendar::ServiceAccount;

use crate::{AccountChangeRefusal, BrowserSignIn, ControlState, MailcalApp};

/// The section, drawn while the build can connect a Zoom account or one is connected.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ZoomSection {
    /// Each Zoom account connected, in the order it was connected, with its Disconnect.
    pub accounts: Vec<ZoomAccount>,
    /// Connect Zoom, sent as `MeetingServiceIntent::ConnectZoom`: running while the sign-in
    /// starts, while the browser comes up and while it completes. `None` where the build carries
    /// no Zoom client id, which draws no button.
    pub connect: Option<ControlState>,
    /// The sign-in out: while it waits on the browser, a line saying so with its Cancel
    /// (`MeetingServiceIntent::CancelSignIn`). The client's browser driver opens it as it opens an
    /// account's, from `MailcalApp::browser_sign_in`.
    pub browser: Option<BrowserSignIn>,
    /// What the last sign-in or disconnect came to when it did not work, until the next starts.
    pub failure: Option<ZoomFailure>,
}

/// A Zoom account connected for video meetings alone.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ZoomAccount {
    /// The account, as `MeetingServiceIntent::Disconnect` names it.
    pub account: String,
    /// The address Zoom names its user by.
    pub address: String,
    /// Its Disconnect, sent as `MeetingServiceIntent::Disconnect`: running while its sign-in
    /// is erased from the host's store.
    pub disconnect: ControlState,
}

/// Why the last Zoom sign-in or disconnect did not work.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum ZoomFailure {
    /// The sign-in did not complete, for `refusal`.
    SignIn { refusal: AccountChangeRefusal },
    /// The host's store did not let go of `address`'s sign-in, so the account stays connected.
    Disconnect { address: String },
}

/// What the section keeps between signals.
#[derive(Debug, Default)]
pub(crate) struct ZoomWork {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    failure: Option<ZoomFailure>,
    disconnecting: HashSet<String>,
    /// The sign-in out when the page was last signalled, and its stage.
    signalled: Option<(u64, u8)>,
    /// The accounts whose stored sign-in Zoom refused, with their addresses.
    ended: BTreeMap<String, String>,
    /// The sign-in each account has now. An answer to any other changes nothing.
    current: BTreeMap<String, u64>,
    /// How many sign-ins have been named.
    sign_ins: u64,
}

impl ZoomWork {
    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("zoom section mutex poisoned")
    }

    pub(crate) fn failure(&self) -> Option<ZoomFailure> {
        self.inner().failure.clone()
    }

    /// What the last sign-in or disconnect came to: `None` for one that worked or was started
    /// again.
    pub(crate) fn say(&self, failure: Option<ZoomFailure>) {
        self.inner().failure = failure;
    }

    /// Starts disconnecting `account`; `false` while it runs.
    pub(crate) fn disconnect(&self, account: &str) -> bool {
        let mut inner = self.inner();
        inner.failure = None;
        inner.disconnecting.insert(account.to_owned())
    }

    pub(crate) fn disconnected(&self, account: &str, failure: Option<ZoomFailure>) {
        let mut inner = self.inner();
        inner.disconnecting.remove(account);
        inner.failure = failure;
    }

    fn disconnecting(&self, account: &str) -> bool {
        self.inner().disconnecting.contains(account)
    }

    /// Names a sign-in that is being connected.
    pub(crate) fn next_sign_in(&self) -> u64 {
        let mut inner = self.inner();
        inner.sign_ins += 1;
        inner.sign_ins
    }

    pub(crate) fn set_current(&self, account: &str, sign_in: u64) {
        self.inner().current.insert(account.to_owned(), sign_in);
    }

    pub(crate) fn is_current(&self, account: &str, sign_in: u64) -> bool {
        self.inner().current.get(account) == Some(&sign_in)
    }

    pub(crate) fn has_current(&self, account: &str) -> bool {
        self.inner().current.contains_key(account)
    }

    pub(crate) fn forget_current(&self, account: &str) {
        self.inner().current.remove(account);
    }

    /// Notes whether Zoom refused `account`'s stored sign-in; whether that changed.
    pub(crate) fn note_ended(&self, account: &str, address: &str, ended: bool) -> bool {
        let mut inner = self.inner();
        if ended {
            inner
                .ended
                .insert(account.to_owned(), address.to_owned())
                .is_none()
        } else {
            inner.ended.remove(account).is_some()
        }
    }

    /// The accounts whose stored sign-in Zoom refused, and their addresses, by account.
    pub(crate) fn ended(&self) -> Vec<(String, String)> {
        self.inner()
            .ended
            .iter()
            .map(|(account, address)| (account.clone(), address.clone()))
            .collect()
    }

    /// Whether the sign-in out moved since the page was last signalled, noting `now`.
    pub(crate) fn moved(&self, now: Option<(u64, u8)>) -> bool {
        let mut inner = self.inner();
        let moved = inner.signalled != now;
        inner.signalled = now;
        moved
    }
}

impl MailcalApp {
    /// The Zoom section of Settings → Videoconferencing, or `None` where the build carries no
    /// Zoom client id and no Zoom account is connected.
    pub(crate) fn zoom_section(&self, connected: Vec<ServiceAccount>) -> Option<ZoomSection> {
        let available = mailcal_oauth::credentials::zoom_client_id().is_some();
        let work = &self.account_work.zoom;
        let failure = work.failure();
        let out = self.account_work.browser.zoom();
        let accounts: Vec<ZoomAccount> = connected
            .into_iter()
            .map(|account| ZoomAccount {
                disconnect: ControlState {
                    enabled: !work.disconnecting(&account.account),
                    running: work.disconnecting(&account.account),
                },
                account: account.account,
                address: account.address,
            })
            .collect();
        if !available && accounts.is_empty() {
            return None;
        }
        let working = out.as_ref().is_some_and(|out| out.working);
        Some(ZoomSection {
            accounts,
            connect: available.then_some(ControlState {
                enabled: !working,
                running: working,
            }),
            browser: out.map(|out| out.record),
            failure,
        })
    }
}
