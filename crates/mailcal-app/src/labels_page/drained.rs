//! What a drain pass that sent label changes means for the page and for what this device keeps.

use engine_api::{
    AccountId, DrainOutcome, DrainReport, LabelAxis, LabelChange, LabelColours, LabelId,
    LabelRename, LabelSupport, PendingOpKind, Provider, keyword_for_label,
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
                (true, Some((_, LabelChange::Create { name, .. }))) => {
                    self.keep_drained_create(account, support.as_ref(), name);
                }
                _ => {}
            }
        }
        self.labels_changed_by_outbox(account);
        self.drop_label_books();
        self.redraw_list().await;
    }

    /// A label made by a pass keeps, where this device keeps them, its name and the colour that
    /// was chosen when it was queued; the change that waited carried neither.
    fn keep_drained_create(&self, account: &AccountId, support: Option<&LabelSupport>, name: &str) {
        let Some(support) = support.filter(|support| support.axis == LabelAxis::Keyword) else {
            return;
        };
        let Ok(keyword) = keyword_for_label(name) else {
            return;
        };
        let id = LabelId::Keyword(keyword).to_string();
        if support.rename == LabelRename::OnDevice {
            self.set_local_label_name(account, &id, name);
        }
        let colour = self
            .labels_state()
            .queued_colours
            .remove(&(account.clone(), name.to_owned()));
        if support.colours == LabelColours::OnDevice && colour.is_some() {
            self.set_local_label_colour(account, &id, colour.as_deref());
        }
    }
}
