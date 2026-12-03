//! `mailcal-runtime`: the runtime a core runs on.
//!
//! A [`Core`] is plain state. It declares what it needs read ([`Core::needs`]), changes state on
//! an intent ([`Core::intent`]), and derives a snapshot per surface ([`Core::snapshot`]). The
//! [`Runtime`] does the rest: it asks the host questions, caches the answers, keeps what the
//! person sees while a write is pending, runs keyed tasks and timers, and announces a surface
//! only when its snapshot changed. The host answers questions, draws surfaces and keeps one
//! wake-up; it does nothing else. No async runtime, no clock, no I/O: the crate builds for
//! `wasm32-unknown-unknown` as it does natively.
//!
//! # What the runtime guarantees
//!
//! - **An answer never replaces a newer one.** A needed query has at most one request in flight;
//!   its answer lands only while the query is still needed, and only over an older answer. A query
//!   that leaves the needs takes its request with it, so leaving a folder and coming back drops the
//!   first answer. The last answer of a query that left is kept a while and shown,
//!   [`Status::Loading`], while the query is asked again, but only if no change has overtaken it:
//!   an answer that may predate a change, from a notice, a reconnect or a write of the core's own,
//!   is never shown again. Ids, not server state strings, give the order.
//! - **A read asked before a change notice is always asked again.** A change notice
//!   ([`Event::Changed`]) asks every read it affects again: at once, or as soon as the request in
//!   flight returns. [`Event::Reconnected`] does so for every need.
//! - **One question, one request.** Two surfaces needing one query share its question and its
//!   answer. The questions of one event travel in one batch ([`Output::asked`]).
//! - **A failed read is retried.** A retryable failure is asked again after one second, doubling
//!   per failure up to a minute; the read's [`Status`] says it failed meanwhile. One that is not
//!   retryable waits for a change notice or a reconnect.
//! - **Each write owns its overlay.** [`Cx::write`] names the question, the change it makes, what
//!   the person sees meanwhile and the notices a refusal or a failure raises. The overlay lives
//!   until every read the change affects holds an answer to a question asked after the server
//!   accepted the write. A refusal removes it at once and raises its notice. A transport failure
//!   leaves it unknown whether the write was applied: the overlay goes, the affected reads are
//!   asked again so the server's data wins, and its notice is raised. Two writes carry two
//!   overlays; settling one leaves the other. Overlays come in the order they were declared.
//! - **A task may hold overlays** ([`Started::showing`]) from the event that starts it, so the
//!   person sees the result of a click before the task's first answer. A write the task declares
//!   with an equal overlay takes that one over in the same event, in its place; what the task still
//!   holds goes when it ends, is aborted or is evicted.
//! - **A keyed task is aborted, never resumed.** [`Cx::task`] runs straight-line async whose every
//!   await is a question to the host ([`Io::ask`]), a turn with the core's current state
//!   ([`Io::update`]) or the outcome of a write it declared ([`Io::write`]). A new task under a key
//!   aborts the old one: its questions leave the registry, a late answer to one is ignored, and the
//!   task never runs again. A task may await several at once through any combinator that honours
//!   wakers. A task waiting on anything else, which nothing could ever resume, is evicted, loudly
//!   ([`Output::evicted`]); so is one that wakes itself a thousand times without progress or runs a
//!   hundred thousand updates in one event.
//! - **Timers are keyed.** [`Cx::after`] replaces the timer its key held; timers and tasks keep
//!   keys of their own. [`Output::wake_at`] says when the host should send the next
//!   [`Event::Tick`].
//! - **Ids only rise.** Every question gets a new [`Id`], from the first the host gave
//!   ([`Runtime::new`]), never reused and always below [`Id::LIMIT`]; an answer to an id the
//!   runtime no longer awaits is ignored quietly.
//! - **Deterministic.** Time comes in with each event, tasks run only inside an event, and the same
//!   events produce the same questions and snapshots.
//!
//! What the host owes in return (one reply per id, a new first id for a new runtime, one thread,
//! a new runtime after a panic) is on [`Runtime`].
//!
//! # Rules for writing a core
//!
//! - `needs` reads state and declares; it never mutates. It cannot see answers, so a read that
//!   depends on another's answer goes through a task.
//! - In a task, read state through [`Io::update`] after an `await`, never from a value captured
//!   before it: it may be stale by then. Await nothing but the awaitables of [`Io`].
//! - A key names what it protects. Two flows that must not overlap share a key. A key decides what
//!   the person sees; whether a write is applied twice is the server's to decide, by an operation
//!   id in the question.
//!
//! # Features
//!
//! `serde` derives `Serialize` and `Deserialize` on [`Id`], [`NoticeId`], [`Time`], [`Asked`]
//! (`{ "id": 7, "question": { ... } }`) and [`Answered`] (`{ "id": 7, "folders": [...] }`,
//! `{ "id": 10, "accepted": null }`, `{ "id": 10, "refused": { ... } }`,
//! `{ "id": 7, "failed": { "retryable": true } }`). `testing` adds `testing::TestHost`, a host
//! that answers by hand.

mod cx;
mod declare;
mod executor;
mod reads;
mod runtime;
mod tasks;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod timers;
mod wire;
mod writes;

#[cfg(test)]
mod tests;

pub use crate::{
    cx::{Cx, Data},
    declare::{Core, Needs},
    executor::Started,
    reads::{Read, Status},
    runtime::{Event, Output, Runtime},
    tasks::{Ask, Io, Update},
    wire::{Answered, Asked, Id, NoticeId, Reply, Time},
    writes::{Outcome, Write},
};
