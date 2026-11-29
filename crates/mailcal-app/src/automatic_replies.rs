//! Settings → Automatic replies (`docs/automatic-replies.md`): each account's automatic reply as
//! its server answered it, kept in memory so the page and the notice are drawn from memory and
//! read again at the moments the contract names; the form while the person changes it; and the
//! writes, one at a time, off the caller's thread.
//!
//! **Privacy.** A reply's subject and text are mail content. Nothing here logs them, nor an
//! account's id, which holds its address (`docs/logging.md`). The store keeps no copy of a reply.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::Arc,
    time::Duration,
};

use engine_api::{AccountId, Provider, UtcDateTime, VacationResponse, VacationVocabulary};
use mailcal_viewmodel::automatic_replies::{
    ReplyChangeKind, ReplyFailure, ReplyOffer, ReplyOutcome, ReplyResult,
};

use crate::{App, preferences_file::PreferencesFile};

mod dates;
mod draft;
mod hooks;
mod intent;
mod notice;
mod view;
mod work;
mod write;

pub use intent::{AutomaticRepliesIntent, AutomaticReplyChange};

/// An account's reply as its server answered it.
#[derive(Debug, Clone)]
struct Read {
    /// Which read this is; grows with every read of any account.
    serial: u64,
    reply: VacationResponse,
    vocabulary: VacationVocabulary,
}

/// What reading an account's reply came to.
#[derive(Debug, Clone)]
enum Reading {
    /// The account has not been dialled yet.
    NotKnownYet,
    NotConnected,
    NotOffered,
    /// The last read failed; `last` is the reply as it was last read, which the notice keeps
    /// following.
    Failed {
        failure: ReplyFailure,
        last: Option<Box<Read>>,
    },
    Read(Box<Read>),
}

impl Reading {
    /// The reply as it was last read, whether or not the last read succeeded.
    fn known(&self) -> Option<&Read> {
        match self {
            Self::Read(read) => Some(read),
            Self::Failed { last, .. } => last.as_deref(),
            _ => None,
        }
    }

    fn offer(&self) -> ReplyOffer {
        match self {
            Self::NotKnownYet => ReplyOffer::NotKnownYet,
            Self::NotConnected => ReplyOffer::NotConnected,
            Self::NotOffered => ReplyOffer::NotOffered,
            Self::Failed { .. } | Self::Read(_) => ReplyOffer::Offered,
        }
    }
}

/// A change written to an account's reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    /// The form's reply.
    Save,
    /// The reply as read, switched off.
    TurnOff,
}

impl Change {
    fn kind(self) -> ReplyChangeKind {
        match self {
            Self::Save => ReplyChangeKind::Save,
            Self::TurnOff => ReplyChangeKind::TurnOff,
        }
    }
}

/// A piece of work, run one at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Job {
    /// Reads every account used for mail, all at once.
    ReadAll,
    Read(AccountId),
    Write {
        account: AccountId,
        change: Change,
    },
}

/// What starts [`App::run_automatic_replies`] off the caller's thread, for work the core queues
/// itself.
#[derive(Clone)]
struct Runner(Arc<dyn Fn() + Send + Sync>);

/// What wakes the core after a delay, with the generation it was asked under:
/// [`App::automatic_replies_timer_fired`] is called with it.
#[derive(Clone)]
struct Timer(Arc<dyn Fn(Duration, u64) + Send + Sync>);

/// The edge a timer waits for, and when it was asked for by the wall clock and by the clock the
/// timer counts, which stops while the device sleeps.
#[derive(Debug, Clone, Copy)]
struct Scheduled {
    edge: UtcDateTime,
    asked: UtcDateTime,
    counted: std::time::Instant,
}

/// The wall clock; `None` when it cannot be read.
#[derive(Clone)]
struct Clock(Arc<dyn Fn() -> Option<UtcDateTime> + Send + Sync>);

impl Default for Clock {
    fn default() -> Self {
        Self(Arc::new(|| crate::helpers::now_utc().ok()))
    }
}

macro_rules! opaque_debug {
    ($($name:ident),*) => {$(
        impl core::fmt::Debug for $name {
            fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
                f.write_str(stringify!($name))
            }
        }
    )*};
}
opaque_debug!(Runner, Timer, Clock);

/// Settings → Automatic replies and the notice, as the app holds them.
pub(crate) struct RepliesState {
    selected: Option<AccountId>,
    /// Whether the person chose the account shown; until then the page follows rule 3.
    chosen: bool,
    readings: HashMap<AccountId, Reading>,
    serial: u64,
    /// The selected account's reply as the form holds it.
    draft: Option<draft::Draft>,
    /// The last seed handed to the form's editor.
    seeds: u64,
    jobs: VecDeque<Job>,
    running: Option<Job>,
    /// Whether a run is draining the jobs; a job queued meanwhile is run by it.
    draining: bool,
    runner: Option<Runner>,
    timer: Option<Timer>,
    /// Grows with every timer asked for, so only the last one asked acts.
    timer_generation: u64,
    /// The edge the last timer was asked for, while it waits.
    scheduled: Option<Scheduled>,
    clock: Clock,
    /// When the last read of every reply started, which the foreground waits five minutes after.
    read_all_started: Option<UtcDateTime>,
    /// The reply each account's last Turn off left being sent, by its fingerprint.
    turn_off_failed: HashMap<AccountId, String>,
    outcome: Option<ReplyOutcome>,
    outcome_serial: u64,
    /// The reply each account's notice was dismissed on, by its fingerprint; persisted.
    dismissed: BTreeMap<String, String>,
    file: PreferencesFile,
}

impl RepliesState {
    pub(crate) fn new(file: PreferencesFile) -> Self {
        Self {
            selected: None,
            chosen: false,
            readings: HashMap::new(),
            serial: 0,
            draft: None,
            seeds: 0,
            jobs: VecDeque::new(),
            running: None,
            draining: false,
            runner: None,
            timer: None,
            timer_generation: 0,
            scheduled: None,
            clock: Clock::default(),
            read_all_started: None,
            turn_off_failed: HashMap::new(),
            outcome: None,
            outcome_serial: 0,
            dismissed: file.load().dismissed_automatic_replies,
            file,
        }
    }

    /// Queues `job` unless it waits already; `true` when nothing drains the jobs, so the caller
    /// must start [`App::run_automatic_replies`]. A job like the one running is queued behind it:
    /// a read asked after a reconnect may find what the running one could not.
    fn queue(&mut self, job: Job) -> bool {
        if !self.jobs.contains(&job) {
            self.jobs.push_back(job);
        }
        !std::mem::replace(&mut self.draining, true)
    }

    fn work(&self) -> impl Iterator<Item = &Job> {
        self.running.iter().chain(&self.jobs)
    }

    /// The change written, or waiting to be, to `account`'s reply.
    fn writing(&self, account: &AccountId) -> Option<Change> {
        self.work().find_map(|job| match job {
            Job::Write {
                account: id,
                change,
            } if id == account => Some(*change),
            _ => None,
        })
    }

    /// The change written, or waiting to be, to the shown account's reply.
    fn writing_shown(&self) -> Option<Change> {
        self.writing(self.selected.as_ref()?)
    }

    /// Whether the shown account's reply is being read, or waits to be.
    fn reading_shown(&self) -> bool {
        self.work().any(|job| match job {
            Job::ReadAll => true,
            Job::Read(account) => Some(account) == self.selected.as_ref(),
            Job::Write { .. } => false,
        })
    }

    /// Whether the form's fields are held: a change to the shown reply is written or waits.
    fn fields_held(&self) -> bool {
        self.writing_shown().is_some()
    }

    /// Whether Save, Discard and Refresh are held: the fields are, or the shown reply is being
    /// read. What the page draws as held and what the core refuses are this one answer.
    fn held(&self) -> bool {
        self.fields_held() || self.reading_shown()
    }

    /// The shown account's reply as last read.
    fn shown(&self) -> Option<&Read> {
        match self.readings.get(self.selected.as_ref()?)? {
            Reading::Read(read) => Some(read),
            _ => None,
        }
    }

    /// A seed no editor has been given.
    fn next_seed(&mut self) -> u64 {
        self.seeds += 1;
        self.seeds
    }

    /// Puts the form on `read` for `account`, nothing changed. Its editor keeps its seed where it
    /// shows the same message and nothing was typed there, so a reply read again unchanged leaves
    /// the editor and its caret alone.
    fn form_on(&mut self, account: AccountId, read: &Read) {
        let mut next = draft::Draft::of(account, read, 0);
        next.seed = match self.draft.as_ref() {
            Some(old)
                if old.account == next.account
                    && old.message == draft::Typed::AsRead
                    && old.body() == next.body() =>
            {
                old.seed
            }
            _ => self.next_seed(),
        };
        self.draft = Some(next);
    }

    /// Records what a change to `account`'s reply came to, for its page.
    fn record(&mut self, account: &AccountId, change: Change, result: ReplyResult) {
        self.outcome_serial += 1;
        self.outcome = Some(ReplyOutcome {
            serial: self.outcome_serial,
            account_id: account.as_str().to_owned(),
            change: change.kind(),
            transient: ReplyOutcome::is_transient(&result),
            result,
        });
    }

    /// Drops what waited to be done for `account`, which is gone or no longer used for mail.
    fn drop_jobs_of(&mut self, account: &AccountId) {
        self.jobs.retain(|job| match job {
            Job::Read(id) | Job::Write { account: id, .. } => id != account,
            Job::ReadAll => true,
        });
    }
}

impl<P: Provider> App<P> {
    fn replies_state(&self) -> std::sync::MutexGuard<'_, RepliesState> {
        self.automatic_replies
            .lock()
            .expect("automatic-replies mutex poisoned")
    }
}

#[cfg(test)]
mod tests;
