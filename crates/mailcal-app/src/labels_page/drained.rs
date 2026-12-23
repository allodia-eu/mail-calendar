//! What a drain pass that sent label changes means for the page and for what this device keeps.

use engine_api::{
    AccountId, DrainOutcome, DrainReport, LabelAxis, LabelChange, LabelId, LabelSupport,
    PendingOpKind, Provider, keyword_for_label,
};

use crate::App;

impl<P: Provider> App<P> {
    /// Settles the label changes a drain pass sent: a delete that landed on an account that keeps
    /// a name or colour on this device forgets them, and the page reads the account again.
    /// `queued` is what waited before the pass, which names what each attempted op was.
    pub(crate) async fn settle_drained_label_changes(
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
        let support = self.label_support(account).await;
        for op in &attempted {
            let landed = matches!(op.outcome, DrainOutcome::Succeeded);
            let change = queued.iter().find(|(id, _)| *id == op.id.get());
            match (landed, change) {
                (true, Some((_, LabelChange::Delete { target }))) => {
                    self.forget_local_label(account, &target.to_string());
                }
                (false, Some((_, LabelChange::Create { name, .. })))
                    if matches!(op.outcome, DrainOutcome::Failed { .. }) =>
                {
                    self.forget_refused_create(support.as_ref(), account, name);
                }
                _ => {}
            }
        }
        self.labels_changed_by_outbox(account);
        self.drop_label_books();
        self.redraw_list(account).await;
    }
}

impl<P: Provider> App<P> {
    /// A create the account refused for good leaves no label: what this device kept for it when
    /// it was queued goes.
    fn forget_refused_create(
        &self,
        support: Option<&LabelSupport>,
        account: &AccountId,
        name: &str,
    ) {
        if support.is_some_and(|support| support.axis == LabelAxis::Keyword)
            && let Ok(keyword) = keyword_for_label(name)
        {
            self.forget_local_label(account, &LabelId::Keyword(keyword).to_string());
        }
    }
}
