//! Writing a change to the rules through `replace_rules` on the rules as read, and what it came to
//! (`docs/mail-rules.md` rules 20 and 21). Every rule not changed is handed back as it was read,
//! and an edited rule keeps where it was read from, so the transport copies the rest byte for
//! byte.

use engine_api::{
    AccountId, FailureClass, Kept, LossReason, MailRule, Provider, RulePart, RulesReceipt,
};
use mailcal_rules::mail_rules::{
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
    /// The listing the change was asked on is no longer the one held.
    Stale,
}

impl<P: Provider> App<P> {
    /// Writes `change`, asked on `listing` of `account`'s rules, and reads the rules again when
    /// the server may hold something else now.
    pub(super) async fn write_rules(&self, account: &AccountId, listing: u64, change: Change) {
        // A change taken up after its account went is for nobody: the page has said so.
        if !self.uses_mail(account) {
            return;
        }
        let kind = kind_of(change);
        let (base, rules, edited) = match self.planned_write(account, listing, change) {
            Plan::Write(base, rules, edited) => (base, rules, edited),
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
        let saved = edited.map(|index| (offer::planned(&rules[index], &base.vocabulary), index));
        drop(handle);
        // An account removed, or no longer used for mail, while it was written is forgotten: its
        // answer is for nobody.
        if !self.uses_mail(account) {
            return;
        }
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
                    if kind == RulesChangeKind::Save && edited_kept {
                        state.close_editor_saved(saved);
                    }
                    state.record(kind, RulesResult::Saved { not_kept: rows });
                }
                self.read_rules(account).await;
                // The editor stays open on a rule the account did not keep: it works on the
                // rules this write left, not the ones from before it.
                self.rules_state().rebase_after_own_write();
            }
            Err(err) if err.class() == FailureClass::Conflict => {
                self.read_rules(account).await;
                let mut state = self.rules_state();
                let edited = if kind == RulesChangeKind::Save {
                    state.find_edited_again()
                } else {
                    Ok(RuleElsewhere::Untouched)
                };
                match edited {
                    Ok(edited) => state.record(kind, RulesResult::ChangedElsewhere { edited }),
                    // What was being saved is there: an earlier write landed after all.
                    Err(landed) => {
                        state.close_editor_saved(Some(*landed));
                        let not_kept = Vec::new();
                        state.record(kind, RulesResult::Saved { not_kept });
                    }
                }
            }
            Err(err) if err.requires_confirmation() => {
                log::info!("mail rules: a write went unanswered and may have been made");
                self.read_rules(account).await;
                let mut state = self.rules_state();
                if kind == RulesChangeKind::Save {
                    state.close_editor_saved(saved);
                }
                state.record(kind, RulesResult::MayHaveSaved);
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
    /// What the open editor's Save would write: always on the rules the editor works on, so a
    /// change made elsewhere since, read or not, is the engine's guard's to answer as a conflict
    /// rather than written over.
    fn planned_save(&mut self, account: &AccountId) -> Plan {
        let Some(editor) = self.editor.as_ref().filter(|e| e.account == *account) else {
            return Plan::Stale;
        };
        let base = editor.base.clone();
        let Some(mut rule) = model::rule_of(&editor.draft, &base.folders, &base.vocabulary) else {
            return Plan::Stale;
        };
        let mut rules = base.set.rules.clone();
        let edited = if let Some(index) = editor.editing.filter(|index| *index < rules.len()) {
            rule.origin = rules[index].origin;
            rules[index] = rule;
            index
        } else {
            rules.push(rule);
            rules.len() - 1
        };
        Plan::Write(base, rules, Some(edited))
    }

    /// After the rules changed elsewhere: where the editor's rule is in the listing read since,
    /// with the editor moved onto that listing; `Err` with the rule as written when what was
    /// being saved is there already. A listing that could not be read leaves the editor on the
    /// one it had.
    fn find_edited_again(&mut self) -> Result<RuleElsewhere, Box<(MailRule, usize)>> {
        let Some(editor) = self.editor.as_ref() else {
            return Ok(RuleElsewhere::Untouched);
        };
        let Some(listed) = self.listed(&editor.account).cloned() else {
            return Ok(RuleElsewhere::Untouched);
        };
        // What the plan writes, which is what a write that landed left there.
        let saving = model::rule_of(&editor.draft, &editor.base.folders, &editor.base.vocabulary)
            .map(|rule| offer::planned(&rule, &editor.base.vocabulary));
        let near = editor.editing.unwrap_or(editor.base.set.rules.len());
        let found = locate(editor, &listed, saving.as_ref());
        let Some(editor) = self.editor.as_mut() else {
            return Ok(RuleElsewhere::Untouched);
        };
        let elsewhere = match found {
            Found::Saved => {
                let saved = saving.expect("a rule was being saved");
                let at = listed
                    .set
                    .rules
                    .iter()
                    .enumerate()
                    .filter(|(_, read)| model::same_rule(read, &saved))
                    .min_by_key(|(index, _)| (index.abs_diff(near), *index))
                    .map_or(near, |(index, _)| index);
                return Err(Box::new((saved, at)));
            }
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
        Ok(elsewhere)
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

impl RulesState {
    /// Moves an editor left open by this app's own write onto the rules read after it, finding its
    /// rule there as it was; where the write left it out, the editor makes it anew. Where the
    /// rules now hold fewer copies of it than before, the one left out is the editor's, so a twin
    /// that stayed is never taken for it.
    fn rebase_after_own_write(&mut self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let Some(listed) = self.listed(&editor.account).cloned() else {
            return;
        };
        let at = editor
            .editing
            .zip(editor.original.as_ref())
            .filter(|(_, original)| {
                super::refind::count(&listed.set.rules, original)
                    >= super::refind::count(&editor.base.set.rules, original)
            })
            .and_then(|(at, original)| {
                super::refind::nearest(&listed.set.rules, at, |read| {
                    model::same_rule(read, original)
                })
            });
        if let Some(editor) = self.editor.as_mut() {
            editor.editing = at;
            editor.original = at.map(|index| listed.set.rules[index].clone());
            *editor.base = listed;
        }
    }
}
