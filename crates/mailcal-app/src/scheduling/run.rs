//! The work the scheduling assistant queues, run one piece at a time off the caller's thread:
//! asking the account for busy times, listing its rooms, and finding the names the people index
//! knows. Every piece ends in [`Surface::Scheduling`].
//!
//! An answer lands only in the session that asked: one that arrives after the editor closed, or
//! after another opened, is dropped. Within a session each ask has a serial, and the newer
//! serial wins wherever answers overlap, so a late answer never replaces a newer one.

use std::collections::HashSet;

use engine_api::{
    AccountId, BusyUnknown, CalendarAddress, CanonicalEmail, FailureClass, FreeBusyQuery,
    PersonBusy, Provider, ProviderError, UtcRange,
};
use mailcal_viewmodel::scheduling::{Held, NotOffered, Offer};

use super::{Session, Stamped, plan, plan::Query, view::RoomsSlot};
use crate::{App, Surface};

/// A piece of work, decided under the lock and done outside it.
enum Step {
    Ask {
        session: u64,
        account: AccountId,
        queries: Vec<Query>,
    },
    Rooms {
        session: u64,
        account: AccountId,
    },
    Names {
        addresses: Vec<String>,
        session: u64,
    },
}

impl<P: Provider> App<P> {
    /// Runs the queued work until none is left. What a host starts when
    /// [`App::scheduling_intent`] answers `true`, and from the runner it gave
    /// ([`App::set_scheduling_runner`]), off its own thread.
    pub async fn run_scheduling(&self) {
        {
            let mut state = self.scheduling_state();
            if state.looping {
                return;
            }
            state.looping = true;
            state.started = true;
        }
        loop {
            self.read_the_organiser().await;
            let step = {
                let mut state = self.scheduling_state();
                let now = state.now();
                let step = state
                    .session
                    .as_mut()
                    .and_then(|session| next_step(session, now));
                if step.is_none() {
                    state.looping = false;
                    state.started = false;
                }
                step
            };
            let Some(step) = step else {
                break;
            };
            match step {
                Step::Ask {
                    session,
                    account,
                    queries,
                } => self.ask(session, &account, queries).await,
                Step::Rooms { session, account } => self.list_rooms(session, &account).await,
                Step::Names { addresses, session } => self.find_names(session, &addresses).await,
            }
            self.observer.surface_changed(Surface::Scheduling);
        }
        self.observer.surface_changed(Surface::Scheduling);
    }

    /// Reads the address the session's account organises as, once.
    async fn read_the_organiser(&self) {
        let wanted = {
            let state = self.scheduling_state();
            state
                .session
                .as_ref()
                .filter(|session| session.organiser.is_none())
                .map(|session| (session.id, session.account.clone()))
        };
        let Some((id, account)) = wanted else {
            return;
        };
        let address = self
            .account_handle(&account)
            .await
            .map(|handle| handle.identity.email.clone())
            .unwrap_or_default();
        if let Some(session) = self.scheduling_state().session.as_mut()
            && session.id == id
        {
            session.organiser = Some(address);
        }
    }

    /// Asks for each of `queries`, in turn, and keeps what comes back.
    async fn ask(&self, session: u64, account: &AccountId, queries: Vec<Query>) {
        let handle = self.account_handle(account).await;
        let free_busy = handle
            .as_ref()
            .and_then(|handle| handle.calendar_provider.as_ref())
            .and_then(Provider::free_busy);
        let Some(free_busy) = free_busy else {
            self.refuse(session, NotOffered::ServerCannot);
            return;
        };
        let log = mailcal_account::account_log_handle(account.as_str());
        for query in queries {
            for chunk in query.addresses.chunks(FreeBusyQuery::MAX_ADDRESSES) {
                let Ok(asked) = FreeBusyQuery::new(query.range, chunk.iter().cloned()) else {
                    continue;
                };
                let serial = {
                    let mut state = self.scheduling_state();
                    state.serial += 1;
                    state.serial
                };
                let answer = free_busy.busy_times(account, &asked).await;
                let unknown = match &answer {
                    Ok(report) => report
                        .entries()
                        .iter()
                        .filter(|entry| matches!(entry.busy, PersonBusy::Unknown { .. }))
                        .count(),
                    Err(_) => chunk.len(),
                };
                match &answer {
                    Err(error) if error.class() == FailureClass::InvalidState => {
                        log::info!("scheduling[{log}]: the account cannot show busy times");
                        self.refuse(session, NotOffered::AccountCannot);
                        return;
                    }
                    Err(error) => log::warn!(
                        "scheduling[{log}]: the ask for {} address(es) failed ({:?})",
                        chunk.len(),
                        error.class()
                    ),
                    Ok(_) => log::info!(
                        "scheduling[{log}]: asked {} address(es): {} answered, {unknown} unknown",
                        chunk.len(),
                        chunk.len() - unknown,
                    ),
                }
                self.keep(session, serial, query.range, chunk, answer);
                self.observer.surface_changed(Surface::Scheduling);
            }
        }
    }

    /// Records that the account cannot be asked, for the rest of the session.
    fn refuse(&self, session: u64, reason: NotOffered) {
        if let Some(open) = self.scheduling_state().session.as_mut()
            && open.id == session
        {
            open.offer = Offer::NotOffered(reason);
            open.held.clear();
        }
    }

    /// Keeps `answer` for `addresses` over `range` in the session that asked, if it is open.
    fn keep(
        &self,
        session: u64,
        serial: u64,
        range: UtcRange,
        addresses: &[CalendarAddress],
        answer: Result<engine_api::FreeBusyReport, ProviderError>,
    ) {
        let mut state = self.scheduling_state();
        let at = state.now();
        let Some(open) = state.session.as_mut().filter(|open| open.id == session) else {
            log::info!("scheduling: an answer arrived for an editor that has closed; dropped");
            return;
        };
        for address in addresses {
            let busy = match &answer {
                Ok(report) => report.get(address).cloned(),
                Err(_) => None,
            }
            .unwrap_or(PersonBusy::Unknown {
                reason: BusyUnknown::NotAnswered,
                server_status: None,
            });
            open.record(
                address.as_str(),
                Stamped {
                    held: Held {
                        range,
                        serial,
                        busy,
                    },
                    at,
                },
            );
        }
    }

    /// Lists the account's rooms into the session, once.
    async fn list_rooms(&self, session: u64, account: &AccountId) {
        let handle = self.account_handle(account).await;
        let rooms = handle
            .as_ref()
            .and_then(|handle| handle.calendar_provider.as_ref())
            .and_then(Provider::rooms);
        let slot = match rooms {
            None => RoomsSlot::NotOffered,
            Some(rooms) => match rooms.list_rooms(account).await {
                Ok(list) => {
                    log::info!(
                        "scheduling[{}]: listed {} room(s)",
                        mailcal_account::account_log_handle(account.as_str()),
                        list.rooms.len()
                    );
                    RoomsSlot::listed(&list)
                }
                Err(error) if error.class() == FailureClass::InvalidState => RoomsSlot::NotOffered,
                Err(_) => RoomsSlot::Failed,
            },
        };
        if let Some(open) = self.scheduling_state().session.as_mut()
            && open.id == session
        {
            open.rooms = slot;
        }
    }

    /// Finds the names the people index gives `addresses`, once each.
    async fn find_names(&self, session: u64, addresses: &[String]) {
        let parsed: Vec<CanonicalEmail> = addresses
            .iter()
            .filter_map(|address| CanonicalEmail::parse(address).ok())
            .collect();
        let found = self
            .engine
            .people_by_email(&parsed)
            .await
            .unwrap_or_default();
        let mut state = self.scheduling_state();
        let Some(open) = state.session.as_mut().filter(|open| open.id == session) else {
            return;
        };
        for address in addresses {
            let Some(key) = Session::key(address) else {
                continue;
            };
            let name = CanonicalEmail::parse(address)
                .ok()
                .and_then(|email| found.get(&email))
                .and_then(|person| person.display_name.clone());
            open.names.insert(key, name);
        }
    }
}

impl Session {
    /// Keeps `stamped` as the newest word on `address`, dropping what it makes redundant: older
    /// answers over days it covers entirely.
    fn record(&mut self, address: &str, stamped: Stamped) {
        let held = self.held.entry(address.to_owned()).or_default();
        held.retain(|old| {
            old.held.serial > stamped.held.serial
                || !(stamped.held.range.start() <= old.held.range.start()
                    && old.held.range.end() <= stamped.held.range.end())
        });
        held.push(stamped);
    }
}

/// What to do next in `session` at `now`, taking it off the list; `None` when nothing is left.
fn next_step(session: &mut Session, now: std::time::Duration) -> Option<Step> {
    if matches!(session.rooms, RoomsSlot::Wanted) {
        session.rooms = RoomsSlot::Loading;
        return Some(Step::Rooms {
            session: session.id,
            account: session.account.clone(),
        });
    }
    if !matches!(session.offer, Offer::Offered) {
        session.wanted = false;
        return None;
    }
    let addresses = asked_addresses(session);
    if std::mem::take(&mut session.wanted) {
        let queries = plan::plan(session, &addresses, now);
        if !queries.is_empty() {
            return Some(Step::Ask {
                session: session.id,
                account: session.account.clone(),
                queries,
            });
        }
    }
    let unnamed: Vec<String> = addresses
        .iter()
        .map(|address| address.as_str().to_owned())
        .filter(|address| !session.names.contains_key(address))
        .collect();
    if unnamed.is_empty() {
        return None;
    }
    // Marked as asked now, so a lookup that finds nothing is not repeated.
    for address in &unnamed {
        session.names.insert(address.clone(), None);
    }
    Some(Step::Names {
        addresses: unnamed,
        session: session.id,
    })
}

/// Everybody the session asks about, each once: the organiser, then the roster.
fn asked_addresses(session: &Session) -> Vec<CalendarAddress> {
    let mut seen = HashSet::new();
    session
        .organiser
        .iter()
        .chain(session.people.iter().map(|person| &person.address))
        .filter_map(|address| CalendarAddress::parse(address).ok())
        .filter(|address| seen.insert(address.as_str().to_owned()))
        .collect()
}
