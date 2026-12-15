//! What a drain pass that sent label changes means for the page and for what this device keeps.

use engine_api::{AccountId, DrainOutcome, DrainReport, LabelChange, PendingOpKind, Provider};

use crate::App;

impl<P: Provider> App<P> {
    /// Settles the label changes a drain pass sent: a delete that landed on an account that keeps
    /// a name or colour on this device forgets them, and the page reads the account again.
    /// `queued` is what waited before the pass, which names what each attempted op was.
    pub(crate) fn settle_drained_label_changes(
        &self,
        account: &AccountId,
        report: &DrainReport,
        queued: &[(u64, LabelChange)],
    ) {
        let attempted: Vec<_> = report
            .attempted
            .iter()
            .filter(|op| op.kind == PendingOpKind::MailLabelEdit)
            .collect();
        if attempted.is_empty() {
            return;
        }
        for op in &attempted {
            let landed = matches!(op.outcome, DrainOutcome::Succeeded);
            let change = queued.iter().find(|(id, _)| *id == op.id.get());
            if let (true, Some((_, LabelChange::Delete { target }))) = (landed, change) {
                self.forget_local_label(account, &target.to_string());
            }
        }
        self.labels_changed_by_outbox(account);
    }
}
