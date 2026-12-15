//! Settings → Rules in words: every kind, reason and outcome the core's records carry, worded from
//! the catalog (`docs/mail-rules.md`). The core decides what each one is; this file only says it.

use mailcal_bindings::{
    FolderRole, RuleActionKind, RuleActionRow, RuleActionSummary, RuleConditionKind,
    RuleConditionSummary, RuleElsewhere, RuleFolder, RuleKept, RuleLoss, RuleLossReason, RulePart,
    RuleReceiptRow, RuleSizeUnit, RuleSummary, RuleTextOperator, RuleValueRefusal, RulesAccount,
    RulesFailure, RulesOffer, RulesOutcome, RulesResult,
};

use crate::{l10n, ui::folder_names::folder_label};

/// Between parts of one line: the conditions of a summary, an account and its offer.
const BETWEEN: &str = " · ";

/// What the picker says beside an account that does not offer rules; nothing for one that does.
pub(super) fn offer(offer: RulesOffer) -> Option<&'static str> {
    match offer {
        RulesOffer::Offered => None,
        RulesOffer::NotOffered => Some(l10n::rules_offer_not_offered()),
        RulesOffer::NotConnected => Some(l10n::rules_offer_not_connected()),
        RulesOffer::NotKnownYet => Some(l10n::rules_offer_not_known_yet()),
    }
}

/// An account as the picker lists it: its address, and what it offers where that is not rules.
pub(super) fn account(account: &RulesAccount) -> String {
    super::super::per_account::account_label(&account.email, offer(account.offer))
}

pub(super) fn failure(failure: RulesFailure) -> &'static str {
    match failure {
        RulesFailure::Unreachable => l10n::rules_failure_unreachable(),
        RulesFailure::SignIn => l10n::rules_failure_sign_in(),
        RulesFailure::NotPermitted => l10n::rules_failure_not_permitted(),
        RulesFailure::StorageFull => l10n::rules_failure_storage_full(),
        RulesFailure::NotAccepted => l10n::rules_failure_not_accepted(),
        RulesFailure::Failed => l10n::rules_failure_failed(),
    }
}

pub(super) fn condition_kind(kind: RuleConditionKind) -> &'static str {
    match kind {
        RuleConditionKind::From => l10n::rules_condition_from(),
        RuleConditionKind::To => l10n::rules_condition_to(),
        RuleConditionKind::Cc => l10n::rules_condition_cc(),
        RuleConditionKind::ToOrCc => l10n::rules_condition_to_or_cc(),
        RuleConditionKind::Subject => l10n::rules_condition_subject(),
        RuleConditionKind::Body => l10n::rules_condition_body(),
        RuleConditionKind::Header => l10n::rules_condition_header(),
        RuleConditionKind::SentToMe => l10n::rules_condition_sent_to_me(),
        RuleConditionKind::HasAttachment => l10n::rules_condition_has_attachment(),
        RuleConditionKind::LargerThan => l10n::rules_condition_larger_than(),
        RuleConditionKind::SmallerThan => l10n::rules_condition_smaller_than(),
        RuleConditionKind::ImportanceHigh => l10n::rules_condition_importance_high(),
        RuleConditionKind::ImportanceLow => l10n::rules_condition_importance_low(),
    }
}

pub(super) fn operator(operator: RuleTextOperator) -> &'static str {
    match operator {
        RuleTextOperator::Contains => l10n::rules_operator_contains(),
        RuleTextOperator::Is => l10n::rules_operator_is(),
        RuleTextOperator::Words => l10n::rules_operator_words(),
    }
}

/// A size unit as a picker words it.
pub(super) fn size_unit(unit: RuleSizeUnit) -> &'static str {
    match unit {
        RuleSizeUnit::Kb => l10n::rules_kilobytes(),
        RuleSizeUnit::Mb => l10n::rules_megabytes(),
    }
}

pub(super) fn action_kind(kind: RuleActionKind) -> &'static str {
    match kind {
        RuleActionKind::MoveToFolder => l10n::rules_action_move_to_folder(),
        RuleActionKind::CopyToFolder => l10n::rules_action_copy_to_folder(),
        RuleActionKind::MoveToTrash => l10n::rules_action_move_to_trash(),
        RuleActionKind::MarkRead => l10n::rules_action_mark_read(),
        RuleActionKind::Flag => l10n::rules_action_flag(),
        RuleActionKind::ApplyLabel => l10n::rules_action_apply_label(),
        RuleActionKind::MarkImportanceHigh => l10n::rules_action_mark_importance_high(),
        RuleActionKind::MarkImportanceLow => l10n::rules_action_mark_importance_low(),
        RuleActionKind::Forward => l10n::rules_action_forward(),
        RuleActionKind::Redirect => l10n::rules_action_redirect(),
        RuleActionKind::Delete => l10n::rules_action_delete(),
    }
}

pub(super) fn refusal(refusal: RuleValueRefusal) -> &'static str {
    match refusal {
        RuleValueRefusal::Empty => l10n::rules_refusal_empty(),
        RuleValueRefusal::LineBreak => l10n::rules_refusal_line_break(),
        RuleValueRefusal::NotAnAddress => l10n::rules_refusal_not_an_address(),
        RuleValueRefusal::NotANumber => l10n::rules_refusal_not_a_number(),
        RuleValueRefusal::NotAHeaderName => l10n::rules_refusal_not_a_header_name(),
    }
}

pub(super) fn loss_reason(reason: RuleLossReason) -> &'static str {
    match reason {
        RuleLossReason::NotExpressible => l10n::rules_loss_not_expressible(),
        RuleLossReason::Approximated => l10n::rules_loss_approximated(),
        RuleLossReason::MissingFolder => l10n::rules_loss_missing_folder(),
        RuleLossReason::ForwardNotAllowed => l10n::rules_loss_forward_not_allowed(),
        RuleLossReason::LimitExceeded => l10n::rules_loss_limit_exceeded(),
        RuleLossReason::LabelBesideArchive => l10n::rules_loss_label_beside_archive(),
        RuleLossReason::InError => l10n::rules_loss_in_error(),
        RuleLossReason::OtherServer => l10n::rules_loss_other_server(),
        RuleLossReason::NotWritten => l10n::rules_loss_not_written(),
        RuleLossReason::LeftBeside => l10n::rules_loss_left_beside(),
    }
}

/// A part of a rule by its name, counting rows from 1 as a person does.
pub(super) fn part(part: RulePart) -> String {
    let number = |index: u32| (u64::from(index) + 1).to_string();
    match part {
        RulePart::Rule => l10n::rules_part_rule().to_owned(),
        RulePart::Mode => l10n::rules_part_mode().to_owned(),
        RulePart::Condition { index } => l10n::rules_part_condition(&number(index)),
        RulePart::Exception { index } => l10n::rules_part_exception(&number(index)),
        RulePart::Action { index } => l10n::rules_part_action(&number(index)),
        RulePart::Stop => l10n::rules_part_stop().to_owned(),
        RulePart::Enabled => l10n::rules_part_enabled().to_owned(),
        RulePart::Name => l10n::rules_part_name().to_owned(),
        RulePart::Order => l10n::rules_part_order().to_owned(),
    }
}

/// A part lost, and why: "Condition 2: This account’s rules cannot do this."
pub(super) fn loss(loss: &RuleLoss) -> String {
    l10n::rules_loss_line(&part(loss.part), loss_reason(loss.reason))
}

/// How much of a rule was kept; nothing for a rule kept whole.
pub(super) fn kept(kept: RuleKept) -> Option<&'static str> {
    match kept {
        RuleKept::Whole => None,
        RuleKept::Reduced => Some(l10n::rules_kept_reduced()),
        RuleKept::Disabled => Some(l10n::rules_kept_disabled()),
        RuleKept::NotKept => Some(l10n::rules_kept_not_kept()),
    }
}

/// A folder as the picker names it, beside its indent: the app's own word for a role, else its
/// name.
pub(super) fn folder(folder: &RuleFolder) -> String {
    folder_label(folder.role.as_ref(), &folder.name)
}

/// A folder as a summary names it: the app's own word for a role, else its name with the folders
/// it sits inside, so two folders of one name are told apart.
fn folder_in_summary(folder: &RuleFolder) -> String {
    folder_label(folder.role.as_ref(), &folder.path)
}

/// A folder a rule files into: the one the account lists, else the path the rule names it by,
/// else the role it files by, named as that role's folder is, else a folder the account no
/// longer has.
pub(super) fn unlisted_or(
    listed: Option<String>,
    path: Option<&str>,
    role: Option<FolderRole>,
) -> String {
    listed
        .or_else(|| path.map(str::to_owned))
        .or_else(|| role_name(role?))
        .unwrap_or_else(|| l10n::rules_summary_unknown_folder().to_owned())
}

/// What an action row's folder picker says while no folder of the editor's is chosen: the folder
/// the row names by its name, its role or the path the rule names it by; a folder the account no
/// longer has; else "Choose a folder".
pub(super) fn unchosen_folder(row: &RuleActionRow) -> String {
    row.folder_name
        .clone()
        .or_else(|| role_name(row.folder_role?))
        .or_else(|| row.folder_path.clone())
        .unwrap_or_else(|| {
            if row.folder_gone {
                l10n::rules_summary_unknown_folder()
            } else {
                l10n::rules_choose_folder()
            }
            .to_owned()
        })
}

/// The app's own word for a role's folder; none for a role it has no word for.
fn role_name(role: FolderRole) -> Option<String> {
    let named = folder_label(Some(&role), "");
    (!named.is_empty()).then_some(named)
}

/// One condition as a kind with its values, never a sentence: "From contains ada@test.local or
/// grace@test.local", "Larger than 512 KB".
pub(super) fn condition(condition: &RuleConditionSummary) -> String {
    let Some(kind) = condition.kind else {
        return l10n::rules_summary_unknown_condition().to_owned();
    };
    let values = condition
        .values
        .iter()
        .map(|value| match (condition.size_amount, condition.size_unit) {
            (Some(count), Some(unit)) => {
                let count = i64::try_from(count).unwrap_or(i64::MAX);
                match unit {
                    RuleSizeUnit::Kb => l10n::rules_size_kb(count),
                    RuleSizeUnit::Mb => l10n::rules_size_mb(count),
                }
            }
            _ => value.clone(),
        })
        .collect::<Vec<_>>()
        .join(&format!(" {} ", l10n::rules_summary_or()));
    [
        Some(condition_kind(kind).to_owned()),
        condition.header.clone(),
        condition.operator.map(|said| operator(said).to_owned()),
        (!values.is_empty()).then_some(values),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// One action as a kind with what it names: "Move to folder Archive", "Forward to ada@test.local".
pub(super) fn action(action: &RuleActionSummary) -> String {
    let Some(kind) = action.kind else {
        return l10n::rules_summary_unknown_action().to_owned();
    };
    let named = if action.takes_folder {
        Some(unlisted_or(
            action.folder.as_ref().map(folder_in_summary),
            action.folder_path.as_deref(),
            action.folder_role,
        ))
    } else if !action.labels.is_empty() {
        Some(
            action
                .labels
                .iter()
                .map(|label| label.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        )
    } else {
        (!action.addresses.is_empty()).then(|| action.addresses.join(", "))
    };
    match named {
        Some(named) => format!("{} {named}", action_kind(kind)),
        None => action_kind(kind).to_owned(),
    }
}

/// A rule's title: its name, else what it does, its first condition and its first action as its
/// summary words them ("From has the words bob → Copy to folder Archive / 2026"), a rule without
/// conditions starting with "Every message".
pub(super) fn title(name: Option<&str>, summary: Option<&RuleSummary>) -> String {
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    let Some((summary, first)) =
        summary.and_then(|summary| Some((summary, summary.actions.first()?)))
    else {
        return l10n::rules_unnamed().to_owned();
    };
    let when = summary
        .conditions
        .first()
        .map_or_else(|| l10n::rules_summary_every_message().to_owned(), condition);
    l10n::rules_title_unnamed(&when, &action(first))
}

/// What a rule does, a line per list: its conditions, its exceptions, and its actions with whether
/// it stops later rules.
pub(super) fn summary(summary: &RuleSummary) -> Vec<String> {
    let conditions = summary.conditions.iter().map(condition).collect::<Vec<_>>();
    let mut lines = vec![match conditions.len() {
        0 => l10n::rules_summary_every_message().to_owned(),
        1 => l10n::rules_summary_when(&conditions[0]),
        _ if summary.match_any => l10n::rules_summary_when_any(&conditions.join(BETWEEN)),
        _ => l10n::rules_summary_when_all(&conditions.join(BETWEEN)),
    }];
    if !summary.exceptions.is_empty() {
        let exceptions = summary.exceptions.iter().map(condition).collect::<Vec<_>>();
        lines.push(l10n::rules_summary_except(&exceptions.join(BETWEEN)));
    }
    // An action not chosen yet is left out, and its line with it (`docs/mail-rules.md` rule 12).
    if summary.actions.is_empty() {
        return lines;
    }
    let actions = summary
        .actions
        .iter()
        .map(action)
        .collect::<Vec<_>>()
        .join(BETWEEN);
    lines.push(if summary.stop {
        l10n::rules_summary_then_stop(&actions)
    } else {
        l10n::rules_summary_then(&actions)
    });
    lines
}

/// A rule a write did not keep whole: its name or its place, how much was kept, and each part
/// lost.
fn receipt(row: &RuleReceiptRow) -> Vec<String> {
    let rule = row
        .name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| l10n::rules_receipt_rule(&(u64::from(row.position) + 1).to_string()));
    let head = match kept(row.kept) {
        Some(kept) => l10n::rules_receipt_line(&rule, kept),
        None => rule,
    };
    std::iter::once(head)
        .chain(row.losses.iter().map(loss))
        .collect()
}

/// What a change came to, a line each: the headline, then any rule the account did not keep
/// whole.
pub(super) fn outcome(outcome: &RulesOutcome) -> Vec<String> {
    match &outcome.result {
        RulesResult::Saved { not_kept } if not_kept.is_empty() => {
            vec![l10n::rules_outcome_saved().to_owned()]
        }
        RulesResult::Saved { not_kept } => {
            std::iter::once(l10n::rules_outcome_saved_with_losses().to_owned())
                .chain(not_kept.iter().flat_map(receipt))
                .collect()
        }
        RulesResult::ChangedElsewhere { edited } => {
            let mut lines = vec![l10n::rules_outcome_changed_elsewhere().to_owned()];
            match edited {
                RuleElsewhere::Untouched => {}
                RuleElsewhere::Changed => lines.push(l10n::rules_elsewhere_changed().to_owned()),
                RuleElsewhere::Removed => lines.push(l10n::rules_outcome_edited_gone().to_owned()),
            }
            lines
        }
        RulesResult::MayHaveSaved => vec![l10n::rules_outcome_may_have_saved().to_owned()],
        RulesResult::AccountGone => vec![l10n::rules_outcome_account_gone().to_owned()],
        RulesResult::Refused { failure: why } => vec![
            l10n::rules_outcome_not_saved().to_owned(),
            failure(*why).to_owned(),
        ],
    }
}

/// The question asked before a rule is deleted: by its name where it has one.
pub(super) fn delete_title(name: Option<&str>) -> String {
    name.map_or_else(
        || l10n::rules_delete_title().to_owned(),
        l10n::rules_delete_title_named,
    )
}

/// The accessible name of the button that removes the row or field at `index` of `part`, counted
/// from 1.
pub(super) fn remove(part: Removes, index: usize) -> String {
    let number = (index + 1).to_string();
    match part {
        Removes::Value => l10n::rules_remove_value(&number),
        Removes::Address => l10n::rules_remove_address(&number),
        Removes::Condition => l10n::rules_remove_condition(&number),
        Removes::Exception => l10n::rules_remove_exception(&number),
        Removes::Action => l10n::rules_remove_action(&number),
        Removes::Label => l10n::rules_remove_label(&number),
    }
}

/// What a remove button takes out.
#[derive(Clone, Copy)]
pub(super) enum Removes {
    Value,
    Address,
    Condition,
    Exception,
    Action,
    Label,
}

/// Whether an outcome reports something that did not go as asked, which is drawn as an error.
pub(super) fn is_failure(outcome: &RulesOutcome) -> bool {
    match &outcome.result {
        RulesResult::Saved { not_kept } => !not_kept.is_empty(),
        RulesResult::ChangedElsewhere { .. }
        | RulesResult::MayHaveSaved
        | RulesResult::AccountGone
        | RulesResult::Refused { .. } => true,
    }
}

#[cfg(test)]
#[path = "rules_words_tests.rs"]
mod tests;
