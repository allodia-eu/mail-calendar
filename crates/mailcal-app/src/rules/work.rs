//! The work Settings → Rules queues, run one piece at a time: asking every account whether it
//! offers rules, reading an account's rules, and writing a change through `replace_rules` on the
//! rules as read (`docs/mail-rules.md`). Every piece ends in [`crate::Surface::Rules`].

use engine_api::{AccountId, Provider};
use engine_core::{
    error::FailureClass,
    rules::{Kept, LossReason, MailRule, RulePart, RulesReceipt},
};
use engine_provider::{ProviderError, TargetRefusal};
use mailcal_viewmodel::rules::{
    RuleKept, RuleReceiptRow, RulesChangeKind, RulesFailure, RulesOffer, RulesResult,
};

use super::{Change, Job, Listed, Listing, RulesState, folders, model, offer};
use crate::{App, Surface};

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
                if matches!(job, Job::Write { .. }) {
                    state.outcome = None;
                }
                state.running = Some(job.clone());
                job
            };
            self.observer.surface_changed(Surface::Rules);
            match job {
                Job::Survey => self.survey_rules().await,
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

    /// Whether `account` offers rules. A provider that says it may is asked for what its rules
    /// can say, which settles it: an IMAP account's ManageSieve service may not have answered its
    /// connect yet, and one that turns out not to be there answers `item_unavailable`. A server
    /// that offers rules and did not answer still offers them; reading them says why.
    async fn offer_of(&self, account: &AccountId) -> RulesOffer {
        let Some(handle) = self.account_handle(account).await else {
            return RulesOffer::NotConnected;
        };
        let Some(provider) = handle.providers.first() else {
            return if handle.dialled {
                RulesOffer::NotConnected
            } else {
                RulesOffer::NotKnownYet
            };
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
    async fn read_rules(&self, account: &AccountId) {
        let listing = self.listing_of(account).await;
        let mut state = self.rules_state();
        let offer = match &listing {
            Listing::NotConnected => RulesOffer::NotConnected,
            Listing::NotOffered => RulesOffer::NotOffered,
            Listing::Failed(_) | Listing::Listed(_) => RulesOffer::Offered,
        };
        state.offers.insert(account.clone(), offer);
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
        let Some(handle) = self.account_handle(account).await else {
            return Listing::NotConnected;
        };
        let Some(provider) = handle.providers.first() else {
            return Listing::NotConnected;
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

    /// Writes `change`, asked on `listing` of `account`'s rules, and reads the rules again when
    /// the server may hold something else now.
    async fn write_rules(&self, account: &AccountId, listing: u64, change: Change) {
        let kind = kind_of(change);
        let Some((base, rules, edited)) = self.planned_write(account, listing, change) else {
            let mut state = self.rules_state();
            state.record(kind, RulesResult::ChangedElsewhere { edited_gone: false });
            return;
        };
        let Some(handle) = self.account_handle(account).await else {
            self.refused(kind, RulesFailure::Unreachable);
            return;
        };
        let Some(provider) = handle.providers.first().and_then(|p| p.mail_rules()) else {
            self.refused(kind, RulesFailure::Failed);
            return;
        };
        let written = provider.replace_rules(account, &base.set, &rules).await;
        drop(handle);
        match written {
            Ok(receipt) => {
                let rows = not_kept(&receipt, &rules, base.offers.order);
                let edited_kept = edited.is_none_or(|index| {
                    receipt
                        .outcomes
                        .iter()
                        .find(|outcome| outcome.source == index)
                        .is_none_or(|outcome| outcome.kept != Kept::NotKept)
                });
                {
                    let mut state = self.rules_state();
                    let outcome = state.record(kind, RulesResult::Saved { not_kept: rows });
                    if kind == RulesChangeKind::Save {
                        if edited_kept {
                            state.editor = None;
                        } else if let Some(editor) = state.editor.as_mut() {
                            editor.outcome = Some(outcome);
                        }
                    }
                }
                self.read_rules(account).await;
            }
            Err(err) if err.class() == FailureClass::Conflict => {
                self.read_rules(account).await;
                let mut state = self.rules_state();
                let gone = kind == RulesChangeKind::Save && state.find_edited_again();
                let outcome =
                    state.record(kind, RulesResult::ChangedElsewhere { edited_gone: gone });
                if let Some(editor) = state.editor.as_mut() {
                    editor.outcome = Some(outcome);
                }
            }
            Err(err) if err.requires_confirmation() => {
                log::info!("mail rules: a write went unanswered and may have been made");
                self.read_rules(account).await;
                let mut state = self.rules_state();
                state.record(kind, RulesResult::MayHaveSaved);
                if kind == RulesChangeKind::Save {
                    state.editor = None;
                }
            }
            Err(err) => {
                log::info!("mail rules: the server refused a write ({:?})", err.class());
                self.refused(kind, failure(&err));
            }
        }
    }

    /// Records that a change was refused for `failure`; an editor that saved it stays open and
    /// says so.
    fn refused(&self, kind: RulesChangeKind, failure: RulesFailure) {
        let mut state = self.rules_state();
        let outcome = state.record(kind, RulesResult::Refused { failure });
        if kind == RulesChangeKind::Save
            && let Some(editor) = state.editor.as_mut()
        {
            editor.outcome = Some(outcome);
        }
    }

    /// The rules as read, the rules to write, and for a save the position of the edited rule
    /// among them; `None` where the listing the change was asked on is no longer the one held.
    fn planned_write(
        &self,
        account: &AccountId,
        listing: u64,
        change: Change,
    ) -> Option<(Listed, Vec<MailRule>, Option<usize>)> {
        let state = self.rules_state();
        let listed = state.listed(account)?.clone();
        let mut rules = listed.set.rules.clone();
        let mut edited = None;
        match change {
            Change::Toggle(index) if listed.serial == listing => {
                let rule = rules.get_mut(index)?;
                rule.enabled = !rule.enabled;
            }
            Change::Move { from, to } if listed.serial == listing => {
                if from >= rules.len() || to >= rules.len() {
                    return None;
                }
                rules.swap(from, to);
            }
            Change::Delete(index) if listed.serial == listing => {
                if index >= rules.len() {
                    return None;
                }
                rules.remove(index);
            }
            Change::Save => {
                let editor = state.editor.as_ref().filter(|e| e.account == *account)?;
                let mut rule = model::rule_of(&editor.draft, &listed.folders, &listed.vocabulary)?;
                // The rule is found where the listing it was opened on had it, or again by what
                // it says; gone, it is added as new.
                let at = match (editor.editing, &editor.original) {
                    (Some(index), _) if editor.listing == listed.serial => Some(index),
                    (Some(_), Some(original)) => rules
                        .iter()
                        .position(|read| model::same_rule(read, original)),
                    _ => None,
                };
                if let Some(index) = at {
                    rule.origin = rules[index].origin;
                    rules[index] = rule;
                    edited = Some(index);
                } else {
                    rules.push(rule);
                    edited = Some(rules.len() - 1);
                }
            }
            _ => return None,
        }
        Some((listed, rules, edited))
    }
}

impl RulesState {
    /// After the rules changed elsewhere: the editor's rule found again in the listing read
    /// since, or made new where it is gone. `true` when it is gone.
    fn find_edited_again(&mut self) -> bool {
        let Some(editor) = self.editor.as_ref() else {
            return false;
        };
        let Some(listed) = self.listed(&editor.account) else {
            return false;
        };
        let serial = listed.serial;
        let found = editor.original.as_ref().and_then(|original| {
            listed
                .set
                .rules
                .iter()
                .position(|read| model::same_rule(read, original))
        });
        let was_new = editor.editing.is_none();
        if let Some(editor) = self.editor.as_mut() {
            editor.listing = serial;
            editor.editing = found;
        }
        !was_new && found.is_none()
    }
}

fn kind_of(change: Change) -> RulesChangeKind {
    match change {
        Change::Toggle(_) => RulesChangeKind::Toggle,
        Change::Move { from, to } if to < from => RulesChangeKind::MoveUp,
        Change::Move { .. } => RulesChangeKind::MoveDown,
        Change::Delete(_) => RulesChangeKind::Delete,
        Change::Save => RulesChangeKind::Save,
    }
}

/// Each rule the write did not keep whole, as the receipt says. What nobody asked for is left
/// out: a place in an order the account keeps none of (`order` false), and the server's own
/// mark of a rule in error, which its row says already.
fn not_kept(receipt: &RulesReceipt, rules: &[MailRule], order: bool) -> Vec<RuleReceiptRow> {
    receipt
        .outcomes
        .iter()
        .filter_map(|outcome| {
            let losses: Vec<_> = outcome
                .losses
                .iter()
                .filter(|loss| order || loss.part != RulePart::Order)
                .filter(|loss| loss.reason != LossReason::SourceInError)
                .map(|loss| offer::loss_view(loss.part, loss.reason))
                .collect();
            let kept = match outcome.kept {
                Kept::NotKept => RuleKept::NotKept,
                Kept::Disabled => RuleKept::Disabled,
                Kept::Reduced if !losses.is_empty() => RuleKept::Reduced,
                _ if losses.is_empty() => return None,
                _ => RuleKept::Whole,
            };
            Some(RuleReceiptRow {
                position: u32::try_from(outcome.source).unwrap_or(u32::MAX),
                name: rules
                    .get(outcome.source)
                    .and_then(|rule| rule.name.as_ref())
                    .map(|name| name.as_str().to_owned()),
                kept,
                losses,
            })
        })
        .collect()
}

/// Why a read or a write failed, as the page says it.
fn failure(err: &ProviderError) -> RulesFailure {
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
