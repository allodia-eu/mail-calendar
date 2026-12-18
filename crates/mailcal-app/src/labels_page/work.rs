//! The work Settings → Labels queues, run one piece at a time: asking every account whether it
//! offers labels, reading an account's labels, and writing a change (`write`). Every piece ends
//! in [`crate::Surface::Labels`].

use engine_api::{AccountId, ApiError, LabelChange, PendingOpKind, PendingOpState, Provider};
use mailcal_viewmodel::{labels::label_palette, labels_page::LabelsOffer};

use super::{Job, LabelsState, Listed, Listing};
use crate::{App, Surface, settings_accounts::Unreached};

impl<P: Provider> App<P> {
    /// Runs the queued work until none is left. What a host starts when
    /// [`App::labels_intent`] answers `true`, off its own thread.
    pub async fn run_labels(&self) {
        // One loop drains the jobs: it owns them from its first job until it finds none left,
        // decided under the lock, so a second start while one runs leaves that one alone.
        let mut owner = false;
        loop {
            let job = {
                let mut state = self.labels_state();
                if !owner && state.running.is_some() {
                    return;
                }
                let Some(job) = state.jobs.pop_front() else {
                    state.running = None;
                    state.draining = false;
                    break;
                };
                owner = true;
                state.running = Some(job.clone());
                job
            };
            self.observer.surface_changed(Surface::Labels);
            match job {
                Job::Survey => self.survey_labels().await,
                Job::Recheck(account) => self.recheck_labels(&account).await,
                Job::Read(account) => self.read_labels(&account).await,
                Job::Write { account, change } => {
                    self.write_labels(&account, change).await;
                }
            }
        }
        self.observer.surface_changed(Surface::Labels);
    }

    /// Asks every account used for mail whether it offers labels, chooses the account shown when
    /// the person chose none, and queues the read of its labels next.
    async fn survey_labels(&self) {
        let senders = self.accounts.senders();
        let asked = senders
            .iter()
            .map(|(id, _)| async move { (id.clone(), self.label_offer(id).await) });
        let offers = futures::future::join_all(asked).await;
        let mut state = self.labels_state();
        state.offers.extend(offers);
        state.show_chosen(&senders, true);
    }

    /// Asks `account` again, after it connected or what it is used for changed.
    async fn recheck_labels(&self, account: &AccountId) {
        let offer = self.label_offer(account).await;
        let senders = self.accounts.senders();
        let mut state = self.labels_state();
        state.offers.insert(account.clone(), offer);
        let shown = state.selected.as_ref() == Some(account);
        state.show_chosen(&senders, shown);
    }

    /// Whether `account` offers labels.
    async fn label_offer(&self, account: &AccountId) -> LabelsOffer {
        match self.labels_listing_of(account).await {
            Listing::NotKnownYet => LabelsOffer::NotKnownYet,
            Listing::NotConnected => LabelsOffer::NotConnected,
            Listing::NotOffered => LabelsOffer::NotOffered,
            Listing::Failed | Listing::Listed(_) => LabelsOffer::Offered,
        }
    }

    /// Whether `account` is still one used for mail, which the page holds anything for.
    pub(super) fn labels_uses_mail(&self, account: &AccountId) -> bool {
        self.accounts
            .senders()
            .iter()
            .any(|(sender, _)| sender == account)
    }

    /// Reads `account`'s labels and keeps what came of it.
    pub(super) async fn read_labels(&self, account: &AccountId) {
        let listing = self.labels_listing_of(account).await;
        // An account removed, or no longer used for mail, while it was read is forgotten.
        if !self.labels_uses_mail(account) {
            return;
        }
        let mut state = self.labels_state();
        let offer = match &listing {
            Listing::NotKnownYet => LabelsOffer::NotKnownYet,
            Listing::NotConnected => LabelsOffer::NotConnected,
            Listing::NotOffered => LabelsOffer::NotOffered,
            Listing::Failed | Listing::Listed(_) => LabelsOffer::Offered,
        };
        state.offers.insert(account.clone(), offer);
        state.lists.insert(account.clone(), listing);
    }

    /// What `account` holds of labels now, from the store: what it offers, the labels with their
    /// looks, and the changes that wait in the outbox.
    pub(super) async fn labels_listing_of(&self, account: &AccountId) -> Listing {
        match crate::settings_accounts::connection(self.account_handle(account).await.as_ref()) {
            Err(Unreached::NotKnownYet) => return Listing::NotKnownYet,
            Err(Unreached::NotConnected) => return Listing::NotConnected,
            Ok(_) => {}
        }
        let Some(support) = self.label_support(account).await else {
            return Listing::NotOffered;
        };
        let looks = match self.label_looks(account).await {
            Ok(looks) => looks,
            Err(err) => {
                log::info!("labels: the store could not list them ({err})");
                return Listing::Failed;
            }
        };
        let queued = self
            .queued_label_ops(account)
            .await
            .into_iter()
            .map(|(_, change)| change)
            .collect();
        Listing::Listed(Box::new(Listed {
            colours: label_palette(&support),
            support,
            looks,
            queued,
        }))
    }

    /// The label changes of `account` that wait in the outbox, oldest first, with their op ids.
    pub(crate) async fn queued_label_ops(&self, account: &AccountId) -> Vec<(u64, LabelChange)> {
        self.engine
            .outbox(account)
            .await
            .map_err(|err: ApiError| log::info!("labels: the outbox could not be read ({err})"))
            .unwrap_or_default()
            .into_iter()
            .filter(|row| row.kind == Some(PendingOpKind::MailLabelEdit))
            .filter(|row| {
                matches!(
                    row.state,
                    PendingOpState::Pending | PendingOpState::InFlight
                )
            })
            .filter_map(|row| Some((row.id.get(), serde_json::from_value(row.payload).ok()?)))
            .collect()
    }
}

impl LabelsState {
    /// Keeps the account the person chose while it is used for mail, else shows one, and queues
    /// the read of its labels next: always where `again`, else when the shown account changed or
    /// its labels have not been read.
    pub(super) fn show_chosen(&mut self, senders: &[(AccountId, String)], again: bool) {
        let present = self
            .selected
            .clone()
            .filter(|id| senders.iter().any(|(sender, _)| sender == id));
        if present.is_none()
            && let Some(gone) = self.selected.clone()
        {
            self.drop_jobs_of(&gone);
            self.chosen = false;
        }
        // Until the person chooses, the first account that offers labels is shown, but never from
        // under a change being written.
        let kept = present.filter(|_| self.chosen || self.writing());
        let shown = kept.or_else(|| self.choose(senders));
        let changed = shown != self.selected;
        self.selected = shown;
        let Some(shown) = self.selected.clone() else {
            return;
        };
        let read = Job::Read(shown.clone());
        if (again || changed || !self.lists.contains_key(&shown))
            && self.running.as_ref() != Some(&read)
            && !self.jobs.contains(&read)
        {
            self.jobs.push_front(read);
        }
    }
}
