//! A fake server's answers about busy times and rooms: scripted per address, recording what was
//! asked, and able to hold an answer back until a test lets it go.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use engine_api::{
    AccountId, BusyKind, BusyPeriod, BusyUnknown, CalendarAddress, FreeBusy, FreeBusyQuery,
    FreeBusyReport, ProviderError, ProviderResult, Room, RoomCoverage, RoomList, Rooms, UtcRange,
};
use tokio::sync::Notify;

/// What the fake says about one address.
#[derive(Debug, Clone)]
pub(crate) enum Says {
    /// Answered, busy over these periods (UTC, `start`, `end`, kind) and free elsewhere.
    Busy(Vec<(String, String, BusyKind)>),
    /// Answered for only this window, free inside it.
    OnlyWindow(String, String),
    /// Gave no busy times.
    Unknown(BusyUnknown),
    /// Left out of the answer altogether.
    Left,
}

/// One ask the fake received.
#[derive(Debug, Clone)]
pub(crate) struct Asked {
    pub(crate) range: UtcRange,
    pub(crate) addresses: Vec<String>,
}

/// The fake's scripted answers and the record of what it was asked.
pub(crate) struct FreeBusyFake {
    says: Mutex<HashMap<String, Says>>,
    /// Every ask, in order.
    pub(crate) asks: Mutex<Vec<Asked>>,
    /// When set, every ask fails with this.
    pub(crate) failure: Mutex<Option<fn() -> ProviderError>>,
    /// While set, an ask waits for [`Self::release`] before it answers.
    pub(crate) held_back: AtomicBool,
    entered: Notify,
    gate: Notify,
    pub(crate) room_list: Mutex<Option<RoomList>>,
    pub(crate) room_reads: AtomicUsize,
}

impl FreeBusyFake {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            says: Mutex::new(HashMap::new()),
            asks: Mutex::new(Vec::new()),
            failure: Mutex::new(None),
            held_back: AtomicBool::new(false),
            entered: Notify::new(),
            gate: Notify::new(),
            room_list: Mutex::new(None),
            room_reads: AtomicUsize::new(0),
        })
    }

    /// Scripts what the server says about `address`; an address nobody scripted is free.
    pub(crate) fn say(&self, address: &str, says: Says) {
        self.says.lock().unwrap().insert(address.to_owned(), says);
    }

    /// Scripts the rooms the server lists.
    pub(crate) fn list(&self, rooms: &[(&str, &str)], coverage: RoomCoverage) {
        let rooms = rooms
            .iter()
            .map(|(address, name)| {
                Room::new(CalendarAddress::parse(address).unwrap()).with_name(*name)
            })
            .collect();
        *self.room_list.lock().unwrap() = Some(RoomList::new(rooms, coverage));
    }

    /// Waits until an ask has arrived and is held back.
    pub(crate) async fn arrived(&self) {
        self.entered.notified().await;
    }

    /// Lets every held-back ask answer.
    pub(crate) fn release(&self) {
        self.held_back.store(false, Ordering::SeqCst);
        self.gate.notify_waiters();
    }

    /// How many asks arrived.
    pub(crate) fn ask_count(&self) -> usize {
        self.asks.lock().unwrap().len()
    }
}

fn instant(raw: &str) -> engine_api::UtcDateTime {
    raw.parse().expect("a UTC instant")
}

fn span(start: &str, end: &str) -> UtcRange {
    UtcRange::new(instant(start), instant(end)).expect("a forward range")
}

#[async_trait::async_trait]
impl FreeBusy for FreeBusyFake {
    async fn busy_times(
        &self,
        _account: &AccountId,
        query: &FreeBusyQuery,
    ) -> ProviderResult<FreeBusyReport> {
        self.asks.lock().unwrap().push(Asked {
            range: *query.range(),
            addresses: query
                .addresses()
                .iter()
                .map(|address| address.as_str().to_owned())
                .collect(),
        });
        if self.held_back.load(Ordering::SeqCst) {
            let released = self.gate.notified();
            tokio::pin!(released);
            released.as_mut().enable();
            self.entered.notify_one();
            released.await;
        }
        let failure = *self.failure.lock().unwrap();
        if let Some(failure) = failure {
            return Err(failure());
        }
        let mut report = FreeBusyReport::builder(query);
        for address in query.addresses() {
            let says = self
                .says
                .lock()
                .unwrap()
                .get(address.as_str())
                .cloned()
                .unwrap_or(Says::Busy(Vec::new()));
            let _ = match says {
                Says::Busy(periods) => report.answered(
                    address,
                    *query.range(),
                    periods
                        .iter()
                        .map(|(start, end, kind)| BusyPeriod::new(span(start, end), kind.clone())),
                ),
                Says::OnlyWindow(start, end) => {
                    report.answered(address, span(&start, &end), Vec::new())
                }
                Says::Unknown(reason) => report.unknown(address, reason, None),
                Says::Left => true,
            };
        }
        Ok(report.finish())
    }
}

#[async_trait::async_trait]
impl Rooms for FreeBusyFake {
    async fn list_rooms(&self, _account: &AccountId) -> ProviderResult<RoomList> {
        self.room_reads.fetch_add(1, Ordering::SeqCst);
        self.room_list
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| ProviderError::invalid_state("no rooms"))
    }
}
