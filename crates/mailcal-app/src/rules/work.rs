//! The work Settings → Rules queues, run one piece at a time: asking every account whether it
//! offers rules, and reading an account's rules (`docs/mail-rules.md`). Writing is `write`. Every
//! piece ends in [`crate::Surface::Rules`].

use std::sync::Arc;

use engine_api::{AccountId, Provider};
use engine_core::error::FailureClass;
use engine_provider::{ProviderError, TargetRefusal};
use mailcal_viewmodel::rules::{RulesFailure, RulesOffer};

use super::{Job, Listed, Listing, folders, offer};
use crate::{Account, App, Surface};

/// What `account` is to its rules before any is asked for: not dialled yet, not connected, or
/// its mail provider. One answer for the offer and the listing, so the two never disagree.
fn connection<P>(account: Option<&Arc<Account<P>>>) -> Result<&P, Listing> {
    let account = account.ok_or(Listing::NotConnected)?;
    match account.providers.first() {
        Some(provider) => Ok(provider),
        None if account.dialled => Err(Listing::NotConnected),
        None => Err(Listing::NotKnownYet),
    }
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
        loop {
            let job = {
                let mut state = self.rules_state();
                let Some(job) = state.jobs.pop_front() else {
                    state.running = None;
                    state.draining = false;
                    break;
                };
                if let Job::Write { change, .. } = &job {
                    // What the last change came to holds until the next starts.
                    state.outcome = None;
                    if *change == super::Change::Save
                        && let Some(editor) = state.editor.as_mut()
                    {
                        editor.outcome = None;
                    }
                }
                state.running = Some(job.clone());
                job
            };
            self.observer.surface_changed(Surface::Rules);
            match job {
                Job::Survey => self.survey_rules().await,
                Job::Recheck(account) => self.recheck_rules(&account).await,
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
    /// account shown when none is (the first that offers rules, else the first), and reads its
    /// rules.
    async fn survey_rules(&self) {
        let senders = self.accounts.senders();
        let asked = senders
            .iter()
            .map(|(id, _)| async move { (id.clone(), self.offer_of(id).await) });
        let offers: Vec<(AccountId, RulesOffer)> = futures::future::join_all(asked).await;
        let selected = {
            let mut state = self.rules_state();
            state.offers.extend(offers.iter().cloned());
            let kept = state
                .selected
                .clone()
                .filter(|id| senders.iter().any(|(sender, _)| sender == id));
            let selected = kept.or_else(|| {
                offers
                    .iter()
                    .find(|(_, offer)| *offer == RulesOffer::Offered)
                    .or(offers.first())
                    .map(|(id, _)| id.clone())
            });
            state.selected.clone_from(&selected);
            selected
        };
        self.observer.surface_changed(Surface::Rules);
        if let Some(account) = selected {
            self.read_rules(&account).await;
        }
    }

    /// Asks `account` again, and reads its rules when it is shown, or nothing is shown yet.
    async fn recheck_rules(&self, account: &AccountId) {
        let offer = self.offer_of(account).await;
        let shown = {
            let mut state = self.rules_state();
            state.offers.insert(account.clone(), offer);
            let used = self
                .accounts
                .senders()
                .iter()
                .any(|(sender, _)| sender == account);
            if used && state.selected.is_none() {
                state.selected = Some(account.clone());
            }
            used && state.selected.as_ref() == Some(account)
        };
        if shown {
            self.read_rules(account).await;
        }
    }

    /// Whether `account` offers rules. A provider that says it may is asked for what its rules
    /// can say, which settles it: an IMAP account's ManageSieve service may not have answered its
    /// connect yet, and one that turns out not to be there answers `item_unavailable`. A server
    /// that offers rules and did not answer still offers them; reading them says why.
    async fn offer_of(&self, account: &AccountId) -> RulesOffer {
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

    /// Reads `account`'s rules, its vocabulary and its folders, and keeps what came of it.
    pub(super) async fn read_rules(&self, account: &AccountId) {
        let listing = self.listing_of(account).await;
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
                let offers = offer::Offers::of(&vocabulary, folder.as_ref());
                Listing::Listed(Box::new(Listed {
                    serial: 0,
                    set,
                    vocabulary,
                    folders,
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
pub(super) fn failure(err: &ProviderError) -> RulesFailure {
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
