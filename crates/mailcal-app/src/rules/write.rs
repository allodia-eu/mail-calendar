//! Writing a change to the rules through `replace_rules` on the rules as read, and what it came to
//! (`docs/mail-rules.md` rules 20 and 21). Every rule not changed is handed back as it was read,
//! and an edited rule keeps where it was read from, so the transport copies the rest byte for
//! byte.

use engine_api::{AccountId, Provider};
use engine_core::{
    error::FailureClass,
    rules::{Kept, LossReason, MailRule, RulePart, RulesReceipt},
};
use mailcal_viewmodel::rules::{
    RuleElsewhere, RuleKept, RuleReceiptRow, RulesChangeKind, RulesFailure, RulesResult,
};

use super::{
    Change, Listed, RulesState, model, offer,
    refind::{Found, locate},
    work::failure,
};
use crate::App;

/// What a change would write.
enum Plan {
    /// The rules as read, the rules to write, and for a save the position of its rule among them.
    Write(Box<Listed>, Vec<MailRule>, Option<usize>),
    /// A save whose rule the account already holds as it would be written.
    Saved,
    /// The listing the change was asked on is no longer the one held.
    Stale,
}

impl<P: Provider> App<P> {
    /// Writes `change`, asked on `listing` of `account`'s rules, and reads the rules again when
    /// the server may hold something else now.
    pub(super) async fn write_rules(&self, account: &AccountId, listing: u64, change: Change) {
        let kind = kind_of(change);
        let (base, rules, edited) = match self.planned_write(account, listing, change) {
            Plan::Write(base, rules, edited) => (base, rules, edited),
            Plan::Saved => {
                let mut state = self.rules_state();
                state.record(
                    kind,
                    RulesResult::Saved {
                        not_kept: Vec::new(),
                    },
                );
                state.editor = None;
                return;
            }
            Plan::Stale => {
                let edited = RuleElsewhere::Untouched;
                self.rules_state()
                    .record(kind, RulesResult::ChangedElsewhere { edited });
                return;
            }
        };
        let handle = self.account_handle(account).await;
        let Some(provider) = handle
            .as_ref()
            .and_then(|handle| handle.providers.first())
            .and_then(|provider| provider.mail_rules())
        else {
            self.rules_state().record(
                kind,
                RulesResult::Refused {
                    failure: RulesFailure::Unreachable,
                },
            );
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
                    state.record(kind, RulesResult::Saved { not_kept: rows });
                    if kind == RulesChangeKind::Save && edited_kept {
                        state.editor = None;
                    }
                }
                self.read_rules(account).await;
            }
            Err(err) if err.class() == FailureClass::Conflict => {
                self.read_rules(account).await;
                let mut state = self.rules_state();
                let edited = if kind == RulesChangeKind::Save {
                    state.find_edited_again()
                } else {
                    Some(RuleElsewhere::Untouched)
                };
                if let Some(edited) = edited {
                    state.record(kind, RulesResult::ChangedElsewhere { edited });
                } else {
                    // What was being saved is there: an earlier write landed after all.
                    let not_kept = Vec::new();
                    state.record(kind, RulesResult::Saved { not_kept });
                    state.editor = None;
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
                let failure = failure(&err);
                self.rules_state()
                    .record(kind, RulesResult::Refused { failure });
            }
        }
    }

    /// What `change`, asked on `listing` of `account`'s rules, would write.
    fn planned_write(&self, account: &AccountId, listing: u64, change: Change) -> Plan {
        let mut state = self.rules_state();
        if change == Change::Save {
            return state.planned_save(account);
        }
        let Some(listed) = state
            .listed(account)
            .filter(|listed| listed.serial == listing)
        else {
            return Plan::Stale;
        };
        let mut rules = listed.set.rules.clone();
        let fits = |index: usize| index < rules.len();
        match change {
            Change::Toggle(index) if fits(index) => rules[index].enabled = !rules[index].enabled,
            Change::Move { from, to } if fits(from) && fits(to) => rules.swap(from, to),
            Change::Delete(index) if fits(index) => {
                rules.remove(index);
            }
            _ => return Plan::Stale,
        }
        Plan::Write(Box::new(listed.clone()), rules, None)
    }
}

impl RulesState {
    /// What the open editor's Save would write: on the latest listing of its account where one is
    /// listed, else on the one it last had, its rule found where it is now.
    fn planned_save(&mut self, account: &AccountId) -> Plan {
        let current = self.listed(account).cloned();
        let Some(editor) = self.editor.as_mut().filter(|e| e.account == *account) else {
            return Plan::Stale;
        };
        let base = current.map_or_else(|| editor.base.clone(), Box::new);
        let Some(mut rule) =
            model::rule_of(&editor.draft, &editor.base.folders, &editor.base.vocabulary)
        else {
            return Plan::Stale;
        };
        let mut rules = base.set.rules.clone();
        let found = locate(editor, &base, Some(&rule));
        let edited = match found {
            Found::Saved => return Plan::Saved,
            Found::At { index, .. } => {
                rule.origin = rules[index].origin;
                rules[index] = rule;
                index
            }
            Found::New | Found::Gone => {
                rules.push(rule);
                rules.len() - 1
            }
        };
        Plan::Write(base, rules, Some(edited))
    }

    /// After the rules changed elsewhere: where the editor's rule is in the listing read since,
    /// with the editor moved onto that listing. `None` when what was being saved is there already.
    /// A listing that could not be read leaves the editor on the one it had.
    fn find_edited_again(&mut self) -> Option<RuleElsewhere> {
        let editor = self.editor.as_ref()?;
        let Some(listed) = self.listed(&editor.account).cloned() else {
            return Some(RuleElsewhere::Untouched);
        };
        let saving = model::rule_of(&editor.draft, &editor.base.folders, &editor.base.vocabulary);
        let found = locate(editor, &listed, saving.as_ref());
        let editor = self.editor.as_mut()?;
        let elsewhere = match found {
            Found::Saved => return None,
            Found::At { index, changed } => {
                editor.editing = Some(index);
                editor.original = Some(listed.set.rules[index].clone());
                if changed {
                    RuleElsewhere::Changed
                } else {
                    RuleElsewhere::Untouched
                }
            }
            Found::New => RuleElsewhere::Untouched,
            Found::Gone => {
                editor.editing = None;
                editor.original = None;
                RuleElsewhere::Removed
            }
        };
        *editor.base = listed;
        Some(elsewhere)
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
