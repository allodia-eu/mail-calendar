//! What crosses between the runtime and its host: ids, time, questions and replies.

use std::{fmt, time::Duration};

/// A question's number. Ids only rise and are never reused, not even after an answer, so an
/// answer can only ever reach the request it was given for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
pub struct Id(u64);

impl Id {
    /// Every id and notice id stays below this, 2^53, the largest integer a JavaScript number
    /// holds exactly, so a host can carry ids as numbers.
    pub const LIMIT: u64 = 1 << 53;

    /// The id as a number, for a host that keys its requests by one.
    pub fn get(self) -> u64 {
        self.0
    }

    /// An id from the number a host was given. Only ids the runtime handed out mean anything;
    /// any other is ignored when answered.
    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A notice's number, which a dismissal names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
pub struct NoticeId(u64);

impl NoticeId {
    /// The id as a number.
    pub fn get(self) -> u64 {
        self.0
    }

    /// An id from the number a host was given.
    pub fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// A point in time, in milliseconds on the host's clock. The host sends it with every event; the
/// runtime has no clock of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
pub struct Time(u64);

impl Time {
    /// The time `millis` milliseconds after the clock's zero.
    pub fn from_millis(millis: u64) -> Self {
        Self(millis)
    }

    /// Milliseconds since the clock's zero.
    pub fn as_millis(self) -> u64 {
        self.0
    }

    /// This time plus `delay`, saturating.
    #[must_use]
    pub fn after(self, delay: Duration) -> Self {
        let millis = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
        Self(self.0.saturating_add(millis))
    }
}

/// A question for the host, with the id its answer carries back.
///
/// With `serde`: `{ "id": 7, "question": { ... } }`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Asked<Q> {
    /// The id to answer with.
    pub id: Id,
    /// The core's question.
    pub question: Q,
}

/// The host's reply to one question.
///
/// With `serde` the reply sits beside the id in [`Answered`]: the core's answer as it serialises
/// (`"folders": [...]`), or `"accepted": null`, `"refused": { ... }`,
/// `"failed": { "retryable": true }`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum Reply<A, R> {
    /// The server applied a write.
    Accepted,
    /// The server refused a write: its verdict, with the core's reason.
    Refused(R),
    /// The question did not reach the server or its answer did not come back. Whether a write
    /// was applied is unknown. `retryable` says whether asking again may help.
    Failed {
        /// Whether asking again may help.
        retryable: bool,
    },
    /// The answer to a read.
    #[cfg_attr(feature = "serde", serde(untagged))]
    Answer(A),
}

impl<A, R> Reply<A, R> {
    /// The answer to a read, if this is one.
    pub fn into_answer(self) -> Option<A> {
        match self {
            Self::Answer(answer) => Some(answer),
            _ => None,
        }
    }
}

/// A reply with the id of the question it answers.
///
/// With `serde`: `{ "id": 7, "folders": [...] }` or `{ "id": 10, "accepted": null }`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Answered<A, R> {
    /// The question's id.
    pub id: Id,
    /// The reply.
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub reply: Reply<A, R>,
}

/// Hands out `next` and moves it on.
///
/// # Panics
///
/// At [`Id::LIMIT`], which a runtime numbering from a clock-based first id reaches only after
/// thousands of years of questions.
pub(crate) fn bump(next: &mut u64) -> u64 {
    let id = *next;
    assert!(id < Id::LIMIT, "ids ran out at 2^53");
    *next = id + 1;
    id
}

/// The pause before the `failures`th consecutive failed read is asked again: one second, doubling
/// with every failure, at most a minute.
pub(crate) fn backoff(failures: u32) -> Duration {
    const FIRST_MS: u64 = 1_000;
    const MAX_MS: u64 = 60_000;
    let doublings = failures.saturating_sub(1).min(16);
    Duration::from_millis((FIRST_MS << doublings).min(MAX_MS))
}
