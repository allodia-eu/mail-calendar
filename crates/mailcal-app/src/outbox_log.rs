//! What the Outbox writes to the log: each queued write a drain pass attempted and what became
//! of it, each answer a person gives a queued send, and what a start-up found left over.
//!
//! A queued send goes out with nobody watching, so the log is the only record of what happened
//! to it (`docs/logging.md`). Every path that changes one leaves a line. None carries anything of
//! the message: an account is its ordinal, a queued write its number in the queue, and a failure
//! its class and the server's own words.

use engine_api::{
    AccountId, DrainOutcome, DrainReport, OpRejection, PendingOpId, PendingOpKind, PendingOpRow,
    PendingOpState, Provider,
};
use engine_core::error::FailureClass;

use crate::App;

/// What a queued write is, in the words a log reader uses.
pub(crate) fn kind_words(kind: PendingOpKind) -> &'static str {
    match kind {
        PendingOpKind::MailSubmit => "send",
        PendingOpKind::MailEdit => "message change",
        PendingOpKind::MailReport => "spam report",
        PendingOpKind::MailDraftPut => "draft save",
        PendingOpKind::MailDraftDelete => "draft removal",
        PendingOpKind::MailboxEdit => "folder change",
        PendingOpKind::MailLabelEdit => "label change",
        PendingOpKind::CalendarRsvp => "invitation reply",
        PendingOpKind::CalendarCreate
        | PendingOpKind::CalendarPatch
        | PendingOpKind::CalendarDocument
        | PendingOpKind::CalendarDelete => "calendar change",
        PendingOpKind::ContactCreate
        | PendingOpKind::ContactPatch
        | PendingOpKind::ContactDelete => "contact change",
    }
}

/// Why an attempt did not go through, in words.
pub(crate) fn class_words(class: FailureClass) -> &'static str {
    match class {
        FailureClass::Retryable => "the server could not be reached or could not answer for now",
        FailureClass::RateLimited => "the server asked to slow down",
        FailureClass::Authentication => "the server refused the sign-in",
        FailureClass::Conflict => "the server's copy had changed",
        FailureClass::InvalidState => "the server cannot do this",
        FailureClass::NeedsResync => "the server's state had moved on",
        FailureClass::Permanent => "the server refused it",
        _ => "an unclassified failure",
    }
}

/// The reason a person's action on a queued write did not take effect.
pub(crate) fn refusal_words(kind: PendingOpKind, refusal: OpRejection) -> &'static str {
    match refusal {
        OpRejection::Unknown => "it is no longer queued",
        OpRejection::Settled => "it has already finished",
        OpRejection::InFlight => "it is on its way to the server right now",
        OpRejection::AwaitingConfirmation if kind == PendingOpKind::MailSubmit => {
            "it may already have been delivered"
        }
        OpRejection::AwaitingConfirmation => "the server may already have made it",
        OpRejection::NotAwaitingConfirmation => "nothing is waiting on that answer",
    }
}

/// Logs each write a drain pass attempted, and its outcome.
///
/// `after` is the queue read once the pass ended. A write that did not go through is still in
/// it, carrying the server's detail, which the pass's own report does not.
pub(crate) fn log_drain_report(acct: usize, report: &DrainReport, after: &[PendingOpRow]) {
    for op in &report.attempted {
        let what = kind_words(op.kind);
        let id = op.id.get();
        let detail = after
            .iter()
            .find(|row| row.id == op.id)
            .and_then(|row| row.detail.as_deref())
            .unwrap_or("no detail");
        match &op.outcome {
            DrainOutcome::Succeeded => {
                log::info!("outbox[a{acct}]: queued {what} {id} went through");
            }
            DrainOutcome::SentNotFiled { detail } => log::warn!(
                "outbox[a{acct}]: queued send {id} was delivered, but its copy was not filed in \
                 Sent: {detail}"
            ),
            DrainOutcome::Parked { class, attempts } => log::info!(
                "outbox[a{acct}]: queued {what} {id} did not go through on attempt {attempts}, \
                 {}; it stays queued: {detail}",
                class_words(*class)
            ),
            DrainOutcome::Failed { class } if op.kind == PendingOpKind::MailSubmit => log::warn!(
                "outbox[a{acct}]: queued send {id} was not sent, {}; it stays in the Outbox \
                 until it is sent again or discarded: {detail}",
                class_words(*class)
            ),
            DrainOutcome::Failed { class } => log::warn!(
                "outbox[a{acct}]: queued {what} {id} did not go through, {}, and will not be \
                 tried again",
                class_words(*class)
            ),
            DrainOutcome::AwaitingConfirmation { detail } => log::warn!(
                "outbox[a{acct}]: queued {what} {id} {}: {detail}",
                unconfirmed_words(op.kind)
            ),
            DrainOutcome::Undecodable { detail } => log::error!(
                "outbox[a{acct}]: queued {what} {id} could not be read by this version of the app \
                 and was dropped: {detail}"
            ),
        }
    }
    for op in &report.withdrawn {
        log::info!(
            "outbox[a{acct}]: queued {} {} is not made: a later change, {}, took its place",
            kind_words(op.kind),
            op.id.get(),
            op.by.get()
        );
    }
    if report.deferred > 0 {
        log::info!(
            "outbox[a{acct}]: {} queued write(s) left for a later pass",
            report.deferred
        );
    }
}

/// What is known of a write the server never confirmed, and what happens to it now: a send and a
/// draft save are held with the user's words, anything else is let go.
fn unconfirmed_words(kind: PendingOpKind) -> &'static str {
    match kind {
        PendingOpKind::MailSubmit => {
            "may have been delivered, but the server did not confirm it; it will not be sent again \
             unless the user says it did not arrive"
        }
        PendingOpKind::MailDraftPut => {
            "may have been stored, but the server did not confirm it; it is held until the draft \
             is saved again or given up"
        }
        _ => {
            "may have been made, but the server did not confirm it; it is not repeated, and the \
             next sync shows what the server holds"
        }
    }
}

/// Logs a person's action on a queued write that took effect.
pub(crate) fn log_action(acct: usize, kind: PendingOpKind, op: PendingOpId, done: &str) {
    log::info!(
        "outbox[a{acct}]: queued {} {}: {done}",
        kind_words(kind),
        op.get()
    );
}

/// Logs why a person's action on a queued write did not take effect.
///
/// Every refusal is a state the user can see resolve itself, or one the row already explains,
/// so the app says what happened and rebuilds rather than raising a question.
pub(crate) fn log_refusal(
    acct: usize,
    kind: PendingOpKind,
    op: PendingOpId,
    action: &str,
    refusal: OpRejection,
) {
    log::info!(
        "outbox[a{acct}]: could not {action} queued {} {}: {}",
        kind_words(kind),
        op.get(),
        refusal_words(kind, refusal)
    );
}

impl<P: Provider> App<P> {
    /// Puts back what the previous run left unfinished in the outbox, and says what is in it.
    ///
    /// Called once at start-up, before any drain or write runs. A write that run was cut off
    /// before it reached the server is made at once; one cut off after may already have been made
    /// and is never repeated: a send or a draft save waits for an answer (`docs/sending.md`), and
    /// anything else is let go for the next sync to show. Without this the next run would still
    /// recover them, but only once their lease lapsed, minutes later.
    pub async fn recover_outbox(&self) {
        match self.engine.recover_interrupted_ops().await {
            Ok(0) => {}
            Ok(count) => log::warn!(
                "outbox: {count} queued write(s) were cut off when the app last stopped; those \
                 that had not reached the server are made now, and the others are not repeated"
            ),
            Err(err) => log::error!(
                "outbox: could not recover the writes the app left unfinished when it last \
                 stopped; they are retried once their attempt expires: {err}"
            ),
        }
        for account in self.account_ids() {
            self.log_outbox_contents(&account).await;
        }
    }

    /// One line per account whose Outbox holds anything, counted by state.
    async fn log_outbox_contents(&self, account: &AccountId) {
        let rows = match self.engine.outbox(account).await {
            Ok(rows) => rows,
            Err(err) => {
                log::warn!("outbox: could not read the queue at start-up: {err}");
                return;
            }
        };
        if rows.is_empty() {
            return;
        }
        let of = |kind: PendingOpKind| rows.iter().filter(move |row| row.kind == Some(kind));
        let sends: Vec<&PendingOpRow> = of(PendingOpKind::MailSubmit).collect();
        let held_drafts = of(PendingOpKind::MailDraftPut)
            .filter(|row| row.state == PendingOpState::NeedsConfirmation)
            .count();
        let others = rows.len() - sends.len() - held_drafts;
        let count = |state: PendingOpState| sends.iter().filter(|row| row.state == state).count();
        let acct = self.account_ordinal(account).await;
        log::info!(
            "outbox[a{acct}]: at start-up, {} send(s) waiting, {} awaiting confirmation, {} not \
             sent; {held_drafts} draft save(s) awaiting confirmation; {others} other queued \
             write(s)",
            count(PendingOpState::Pending) + count(PendingOpState::InFlight),
            count(PendingOpState::NeedsConfirmation),
            count(PendingOpState::Failed),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A log line names the class in words: the enum's own name is our source tree.
    #[test]
    fn every_class_reads_as_words() {
        for class in [
            FailureClass::Retryable,
            FailureClass::RateLimited,
            FailureClass::Authentication,
            FailureClass::Conflict,
            FailureClass::InvalidState,
            FailureClass::NeedsResync,
            FailureClass::Permanent,
        ] {
            let words = class_words(class);
            assert!(!words.contains(&format!("{class:?}")), "{words}");
            assert_ne!(words, "an unclassified failure", "{class:?}");
        }
    }
}
