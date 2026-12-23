//! The work Settings → Rules queues, run one piece at a time: asking every account whether it
//! offers rules, and reading an account's rules (`docs/mail-rules.md`). Writing is `write`. Every
//! piece ends in [`crate::Surface::Rules`].

use std::sync::Arc;

use engine_api::{AccountId, FailureClass, Provider, ProviderError};
use engine_provider::TargetRefusal;
use mailcal_rules::mail_rules::{RulesFailure, RulesOffer};

use super::{Job, Listed, Listing, RulesState, folders, offer};
use crate::{Account, App, Surface, settings_accounts::Unreached};

/// What `account` is to its rules before any is asked for: not dialled yet, not connected, or
/// its mail provider. One answer for the offer and the listing, so the two never disagree.
fn connection<P>(account: Option<&Arc<Account<P>>>) -> Result<&P, Listing> {
    crate::settings_accounts::connection(account).map_err(|unreached| match unreached {
        Unreached::NotKnownYet => Listing::NotKnownYet,
        Unreached::NotConnected => Listing::NotConnected,
    })
}

/// The offer a listing says.
fn offer_of_listing(listing: &Listing) -> RulesOffer {
    match listing {
        Listing::NotKnownYet => RulesOffer::NotKnownYet,
        Listing::NotConnected => RulesOffer::NotConnected,
        Listing::NotOffered => RulesOffer::NotOffered,
        Listing::Failed(_) | Listing::Listed(_) => RulesOffer::Offered,
    }
}

impl<P: Provider> App<P> {
    /// Runs the queued work until none is left. What a host starts when
    /// [`App::rules_intent`] answers `true`, off its own thread.
    pub async fn run_rules(&self) {
        // One loop drains the jobs: it owns them from its first job until it finds none left,
        // decided under the lock, so a second start while one runs leaves that one alone.
        let mut owner = false;
        loop {
            let job = {
                let mut state = self.rules_state();
                if !owner && state.running.is_some() {
                    return;
                }
                let Some(job) = state.jobs.pop_front() else {
                    state.running = None;
                    state.draining = false;
                    break;
                };
                if let Job::Write { change, .. } = &job {
                    // The page's last outcome holds until the next is known, so nothing below it
                    // moves while a change runs; an editor's until its next save starts.
                    if *change == super::Change::Save
                        && let Some(editor) = state.editor.as_mut()
                    {
                        editor.outcome = None;
                    }
                }
                owner = true;
                state.running = Some(job.clone());
                job
            };
            self.observer.surface_changed(Surface::Rules);
            match job {
                Job::Survey => self.survey_rules().await,
                Job::Recheck(account) => self.recheck_rules(&account).await,
                Job::FromMessage { account, key } => {
                    self.open_rule_from_message(&account, &key).await;
                }
                Job::Read(account) => self.read_rules(&account).await,
                Job::Write {
                    account,
                    listing,
                    change,
                } => self.write_rules(&account, listing, change).await,
            }
        }
        self.observer.surface_changed(Surface::Rules);
    }

    /// Asks every account used for mail whether it offers rules, all at once, chooses the
    /// account shown when none is (rule 3), and queues the read of its rules next.
    async fn survey_rules(&self) {
        let senders = self.accounts.senders();
        let asked = senders
            .iter()
            .map(|(id, _)| async move { (id.clone(), self.offer_of(id).await) });
        let offers: Vec<(AccountId, RulesOffer)> = futures::future::join_all(asked).await;
        let mut state = self.rules_state();
        state.unreached.clear();
        state.offers.extend(offers);
        state.show_by_rule_3(&senders, true);
    }

    /// Asks `account` again. It is read again when it is the one shown; one no longer used for
    /// mail that was shown gives way to another by rule 3.
    async fn recheck_rules(&self, account: &AccountId) {
        let offer = self.offer_of(account).await;
        let senders = self.accounts.senders();
        let mut state = self.rules_state();
        // The person asked: an account that was out of reach is tried again at once.
        state.unreached.remove(account);
        state.offers.insert(account.clone(), offer);
        let shown = state.selected.as_ref() == Some(account);
        state.show_by_rule_3(&senders, shown);
    }

    /// Whether `account` offers rules. A provider that says it may is asked for what its rules
    /// can say, which settles it: an IMAP account's ManageSieve service may not have answered its
    /// connect yet, and one that turns out not to be there answers `item_unavailable`. A server
    /// that offers rules and did not answer still offers them; reading them says why.
    pub(super) async fn offer_of(&self, account: &AccountId) -> RulesOffer {
        let handle = self.account_handle(account).await;
        let provider = match connection(handle.as_ref()) {
            Ok(provider) => provider,
            Err(listing) => return offer_of_listing(&listing),
        };
        let Some(rules) = provider.mail_rules() else {
            return RulesOffer::NotOffered;
        };
        match rules.rule_vocabulary(account).await {
            Err(err) if err.is_item_unavailable() => RulesOffer::NotOffered,
            _ => RulesOffer::Offered,
        }
    }

    /// Whether `account` is still one used for mail, which the page holds anything for.
    pub(crate) fn uses_mail(&self, account: &AccountId) -> bool {
        self.accounts
            .senders()
            .iter()
            .any(|(sender, _)| sender == account)
    }

    /// Reads `account`'s rules, its vocabulary and its folders, and keeps what came of it.
    pub(super) async fn read_rules(&self, account: &AccountId) {
        let listing = self.listing_of(account).await;
        // An account removed, or no longer used for mail, while it was read is forgotten: nothing
        // is kept for it.
        if !self.uses_mail(account) {
            return;
        }
        let mut state = self.rules_state();
        state
            .offers
            .insert(account.clone(), offer_of_listing(&listing));
        let listing = match listing {
            Listing::Listed(mut listed) => {
                state.serial += 1;
                listed.serial = state.serial;
                Listing::Listed(listed)
            }
            other => other,
        };
        state.lists.insert(account.clone(), listing);
    }

    async fn listing_of(&self, account: &AccountId) -> Listing {
        let handle = self.account_handle(account).await;
        let provider = match connection(handle.as_ref()) {
            Ok(provider) => provider,
            Err(listing) => return listing,
        };
        let Some(rules) = provider.mail_rules() else {
            return Listing::NotOffered;
        };
        let read = async {
            let vocabulary = rules.rule_vocabulary(account).await?;
            let set = rules.read_rules(account).await?;
            Ok::<_, ProviderError>((vocabulary, set))
        };
        match read.await {
            Ok((vocabulary, set)) => {
                let folders = self.engine.mailboxes(account).await.unwrap_or_default();
                let offered = folders::offered(&folders, &vocabulary);
                let folder = offered
                    .first()
                    .and_then(|folder| folders::named_by(&folder.key, &folders, &vocabulary));
                // The store alone: a list that cannot be read leaves no label to apply.
                let labels = match self.label_looks(account).await {
                    Ok(labels) => labels,
                    Err(_) if vocabulary.label_axis().is_none() => Vec::new(),
                    Err(_) => {
                        log::info!("mail rules: the account's labels could not be read");
                        return Listing::Failed(RulesFailure::Failed);
                    }
                };
                let offers = offer::Offers::of(&vocabulary, folder.as_ref(), &labels);
                Listing::Listed(Box::new(Listed {
                    serial: 0,
                    set,
                    vocabulary,
                    folders,
                    labels,
                    offers,
                }))
            }
            // A service that was offered and turned out not to be there.
            Err(err) if err.is_item_unavailable() => Listing::NotOffered,
            Err(err) => {
                log::info!(
                    "mail rules: the server did not list them ({:?})",
                    err.class()
                );
                Listing::Failed(failure(&err))
            }
        }
    }
}

/// Why a read or a write failed, as the page says it.
pub(crate) fn failure(err: &ProviderError) -> RulesFailure {
    if err.target_refusal() == Some(TargetRefusal::StorageFull) {
        return RulesFailure::StorageFull;
    }
    if err.is_item_unavailable() {
        return RulesFailure::NotAccepted;
    }
    match err.class() {
        FailureClass::Retryable | FailureClass::RateLimited => RulesFailure::Unreachable,
        FailureClass::Authentication => RulesFailure::SignIn,
        FailureClass::Permanent => RulesFailure::NotPermitted,
        _ => RulesFailure::Failed,
    }
}

impl RulesState {
    /// Keeps the account the person chose while it is used for mail, else shows one by rule 3,
    /// and queues the read of its rules next: always where `again`, else when the shown account
    /// changed or its rules have not been read.
    fn show_by_rule_3(&mut self, senders: &[(AccountId, String)], again: bool) {
        let present = self
            .selected
            .clone()
            .filter(|id| senders.iter().any(|(sender, _)| sender == id));
        if present.is_none()
            && let Some(gone) = self.selected.clone()
        {
            self.drop_jobs_of(&gone);
            self.close_editor_of(&gone);
            self.chosen = false;
        }
        // Until the person chooses, rule 3 moves the selection, but never from under an editor or
        // a change being written.
        let kept = present.filter(|_| self.chosen || self.editor.is_some() || self.writing());
        let shown = kept.or_else(|| self.choose(senders));
        let changed = shown != self.selected;
        self.show(shown);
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
