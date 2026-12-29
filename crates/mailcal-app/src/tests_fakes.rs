//! Test fixtures for the runtime/loop tests: the JMAP-shaped [`FakeProvider`], the recording
//! observer, the typed-reference helpers, and the `account`/`app`/`message`/`flat_subjects`
//! builders. The calendar provider and on-demand connectors live in the `calendar` and
//! `connectors` submodules (re-exported here) so each file stays under the 500-line limit;
//! the items the tests use are `pub(super)`, which from the crate root reaches every test module.
//!
//! Declared once, in `lib.rs`, and reached as `use crate::tests_fakes as fakes;`. Never
//! `#[path]`-include it into a test module: each inclusion is a distinct type, and every distinct
//! provider type compiles the whole generic `App` once more, which is most of this crate's test
//! build. Not every test module uses every fixture, so `dead_code` and unused re-exports are
//! allowed rather than gated per item.
#![allow(dead_code, unused_imports)]

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use engine_api::{AccountId, EmailAddress, Engine, TimeZoneId};
use engine_core::{
    ids::{MailboxId, MessageId, MessageIdHeader, ThreadId},
    mail::{Mailbox, MailboxRole, Message},
    membership::Memberships,
    raw::RawMime,
    sync::{JmapDataType, SyncScope, SyncState, SyncUpdate, SyncWindow},
};
use engine_provider::{
    Capabilities, ConnectionInfo, EmailChunk, EmailStream, MailEdit, MailEditReceipt, Provider,
    ProviderError, ProviderResult, ScopeSync,
};
use mailcal_rules::SnapshotRow;
use mailcal_viewmodel::MailboxListSnapshot;
use tokio::sync::Notify;

use crate::{
    Account, App, AppObserver, EventRef, FolderRef, Intent, MailboxConnector, MessageRef, Surface,
    Telemetry, ThreadRef, TimeZoneInit,
};

#[path = "tests_fakes/calendar.rs"]
mod calendar;
#[path = "tests_fakes/calendar_builders.rs"]
mod calendar_builders;
#[path = "tests_fakes/calendar_variants.rs"]
mod calendar_variants;
#[path = "tests_fakes/calendar_windowed.rs"]
mod calendar_windowed;
#[path = "tests_fakes/calendar_written.rs"]
mod calendar_written;

#[path = "tests_fakes/connectors.rs"]
mod connectors;
#[path = "tests_fakes/fixtures.rs"]
mod fixtures;
#[path = "tests_fakes/free_busy.rs"]
mod free_busy;
#[path = "tests_fakes/invitation.rs"]
mod invitation;
#[path = "tests_fakes/labels.rs"]
mod labels;
#[path = "tests_fakes/provider.rs"]
mod provider;
#[path = "tests_fakes/rules.rs"]
mod rules;
#[path = "tests_fakes/vacation.rs"]
mod vacation;

pub(super) use calendar::CalendarFake;
pub(super) use calendar_builders::{
    calendar_account, calendar_app, calendar_app_on, calendar_app_with_prefs, event_from_today,
    occurrence_wall_clock_of, stored_event, weekly_event_from_today,
    weekly_event_with_a_moved_occurrence,
};
pub(super) use connectors::{
    FakeConnector, FlakyConnector, ObservingConnector, SyncFailingConnector,
};
pub(super) use fixtures::{evt, message, msg, open_folder, thread_ref, threaded, unthreaded};
pub(super) use free_busy::{FreeBusyFake, Says};
pub(super) use invitation::{
    ALIAS, CALENDAR_ACCOUNT, EVENT_KEY, InvitationFake, MEETING_UID, MESSAGE_KEY, MINTED_NAME,
    OTHER_MAILBOX, RecordedPuts, RecordedRsvps as InvitationRsvps, RecordedSends, invitation_app,
    invitation_app_with_prefs, linked_invitation_app, shared_calendar_app,
};
pub(super) use labels::{FakeLabels, colour, label_id};
pub(super) use provider::{EditAnswer, EditGate, FakeProvider, SourceFailure};
pub(super) use rules::{FakeRules, engine, gmail_vocabulary, sieve_vocabulary};
pub(super) use vacation::{FakeVacation, jmap_vacation};

/// Records the surfaces the app signals, so the test can assert the loop fired.
pub(super) struct RecordingObserver {
    pub(super) surfaces: Arc<Mutex<Vec<Surface>>>,
}

impl AppObserver for RecordingObserver {
    fn surface_changed(&self, surface: Surface) {
        self.surfaces.lock().unwrap().push(surface);
    }
}

/// Wraps `provider` as an account `id` (its identity is `me@<id>.local`, mail only).
pub(super) fn account(id: &str, provider: FakeProvider) -> Account<FakeProvider> {
    account_with(id, vec![provider])
}

/// An account `id` whose mail is served by several folder-scoped providers, as a real account's is
/// : so a test can give one scope a different fate from its siblings.
pub(super) fn account_with(id: &str, providers: Vec<FakeProvider>) -> Account<FakeProvider> {
    Account {
        id: AccountId::try_from(id).unwrap(),
        providers: providers.into(),
        calendar_provider: None,
        meetings: None,
        contact_providers: Vec::new(),
        identity: EmailAddress::new(format!("me@{id}.local")),
        dialled: true,
        uses_mail: true,
    }
}

/// Builds an in-memory app over `accounts`, recording signalled surfaces into `surfaces`.
pub(super) fn app(
    accounts: Vec<Account<FakeProvider>>,
    surfaces: &Arc<Mutex<Vec<Surface>>>,
) -> App<FakeProvider> {
    app_on(Engine::open_in_memory().unwrap(), accounts, surfaces)
}

/// [`app`], over `engine`.
pub(super) fn app_on(
    engine: Engine,
    accounts: Vec<Account<FakeProvider>>,
    surfaces: &Arc<Mutex<Vec<Surface>>>,
) -> App<FakeProvider> {
    App::new(
        engine,
        accounts,
        TimeZoneInit {
            device_zone: TimeZoneId::utc(),
            prefs_path: None,
        },
        None,
        Arc::new(RecordingObserver {
            surfaces: Arc::clone(surfaces),
        }),
        Telemetry::off(),
    )
}

/// Builds an in-memory app over `accounts` whose preferences persist to `prefs_path`, so a
/// test can prove a setting survives a relaunch (a fresh app over the same path). The device
/// zone is UTC (no timezone prompt), so only the setting under test drives behaviour.
pub(super) fn app_with_prefs(
    accounts: Vec<Account<FakeProvider>>,
    prefs_path: std::path::PathBuf,
    surfaces: &Arc<Mutex<Vec<Surface>>>,
) -> App<FakeProvider> {
    App::new(
        Engine::open_in_memory().unwrap(),
        accounts,
        TimeZoneInit {
            device_zone: TimeZoneId::utc(),
            prefs_path: Some(prefs_path),
        },
        None,
        Arc::new(RecordingObserver {
            surfaces: Arc::clone(surfaces),
        }),
        // The analytics consent decision lives in the same preferences file, so hand telemetry
        // the same path: a test can then prove a consent choice survives a relaunch. Still
        // `off` (no device, no sink) so nothing is ever built or sent from a test.
        Telemetry::off(),
    )
}

/// Builds an in-memory app over `accounts` with an on-demand `connector`, recording
/// signalled surfaces into `surfaces`.
pub(super) fn app_with_connector<C: MailboxConnector<FakeProvider> + 'static>(
    accounts: Vec<Account<FakeProvider>>,
    connector: C,
    surfaces: &Arc<Mutex<Vec<Surface>>>,
) -> App<FakeProvider> {
    App::new(
        Engine::open_in_memory().unwrap(),
        accounts,
        TimeZoneInit {
            device_zone: TimeZoneId::utc(),
            prefs_path: None,
        },
        Some(Box::new(connector)),
        Arc::new(RecordingObserver {
            surfaces: Arc::clone(surfaces),
        }),
        Telemetry::off(),
    )
}

pub(super) fn flat_subjects(snapshot: &MailboxListSnapshot) -> Vec<String> {
    snapshot
        .rows
        .iter()
        .filter_map(|row| match row {
            SnapshotRow::Flat(r) => Some(r.subject.clone()),
            SnapshotRow::Thread(_) => None,
        })
        .collect()
}

pub(super) fn flat_previews(snapshot: &MailboxListSnapshot) -> Vec<String> {
    snapshot
        .rows
        .iter()
        .filter_map(|row| match row {
            SnapshotRow::Flat(r) => Some(r.preview.clone()),
            SnapshotRow::Thread(_) => None,
        })
        .collect()
}
