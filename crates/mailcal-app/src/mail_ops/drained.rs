//! What a drain pass that sent a waiting move, delete or spam report means for the row it hid.

use engine_api::{
    AccountId, DrainOutcome, DrainReport, MailEdit, MessageReport, PendingOpId, PendingOpKind,
    PendingOpRow, PendingOpState, Provider, ProviderKey,
};

use super::WriteEnd;
use crate::App;

/// A waiting write that took its message off the list.
pub(crate) struct QueuedRemoval {
    op: PendingOpId,
    message: ProviderKey,
}

/// The writes in `rows` that take a message off the list, in the order they were made.
pub(crate) fn queued_removals(rows: &[PendingOpRow]) -> Vec<QueuedRemoval> {
    let waiting = |row: &&PendingOpRow| {
        matches!(
            row.state,
            PendingOpState::Pending | PendingOpState::InFlight
        )
    };
    rows.iter()
        .filter(waiting)
        .filter_map(|row| {
            let message = match row.kind? {
                PendingOpKind::MailEdit => {
                    match serde_json::from_value(row.payload.clone()).ok()? {
                        MailEdit::MoveTo { target, .. } | MailEdit::Delete { target } => target,
                        _ => return None,
                    }
                }
                PendingOpKind::MailReport => {
                    serde_json::from_value::<MessageReport>(row.payload.clone())
                        .ok()?
                        .target
                }
                _ => return None,
            };
            Some(QueuedRemoval {
                op: row.id,
                message,
            })
        })
        .collect()
}

impl<P: Provider> App<P> {
    /// Lets each hidden row follow what became of the write that hid it: back on the list when the
    /// server refused it, and until the next sync says when its answer was lost. A message that a
    /// later write still waits to move stays off the list. `queued` is what waited before the
    /// pass, `after` the outbox once it ended.
    pub(crate) fn settle_drained_removals(
        &self,
        account: &AccountId,
        report: &DrainReport,
        queued: &[QueuedRemoval],
        after: &[PendingOpRow],
    ) {
        let waiting = queued_removals(after);
        for op in &report.attempted {
            let end = match op.outcome {
                DrainOutcome::Failed { .. } | DrainOutcome::Undecodable { .. } => WriteEnd::Refused,
                DrainOutcome::AwaitingConfirmation { .. } => WriteEnd::Unconfirmed,
                _ => continue,
            };
            let Some(removal) = queued.iter().find(|removal| removal.op == op.id) else {
                continue;
            };
            if waiting.iter().all(|later| later.message != removal.message) {
                self.settle_removal(account, &removal.message, end);
            }
        }
    }
}
