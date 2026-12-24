//! The rule as the editor's draft stands, summarised by the function that summarises a row of the
//! page, so a client words both alike. What is not filled in yet (an empty value, a refused one,
//! an action without its folder or its addresses) is left out rather than shown as an error.

use engine_api::{MailRule, Mailbox, Match, RuleVocabulary};
use mailcal_rules::{
    labels::LabelLook,
    mail_rules::{RuleConditionKind, RuleSummary},
};

use super::{
    draft::{self, ActionRow, ConditionRow, Draft},
    model,
};

/// The summary of what `draft` would write as far as it is filled in.
pub(super) fn preview(
    draft: &Draft,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
    looks: &[LabelLook],
) -> RuleSummary {
    let filled = |rows: &[ConditionRow]| rows.iter().filter_map(condition).collect::<Vec<_>>();
    let conditions = filled(&draft.conditions);
    let when = if draft.match_any {
        Match::any(conditions)
    } else {
        Match::all(conditions)
    }
    .except(filled(&draft.exceptions));
    let actions = draft
        .actions
        .iter()
        .filter_map(|row| action(row, folders, vocabulary))
        .collect();
    let mut rule = MailRule::typed(when, actions);
    if draft.stop {
        rule = rule.stopping();
    }
    model::summary_of(&rule, folders, vocabulary, looks).expect("a typed rule has a summary")
}

/// A condition row's condition with only the values that are filled in and accepted; `None`
/// where none is, or its header field's name is not.
fn condition(row: &ConditionRow) -> Option<engine_api::Condition> {
    if row.original.is_some() {
        return model::condition_of(row);
    }
    let mut row = row.clone();
    row.values
        .retain(|value| draft::value_refusal(row.kind, row.unit, value).is_none());
    let unnamed =
        row.kind == RuleConditionKind::Header && draft::header_refusal(&row.header).is_some();
    if unnamed || (draft::takes_values(row.kind) && row.values.is_empty()) {
        return None;
    }
    model::condition_of(&row)
}

/// An action row's action with only the addresses that are accepted; `None` where it still
/// needs its folder or an address.
fn action(
    row: &ActionRow,
    folders: &[Mailbox],
    vocabulary: &RuleVocabulary,
) -> Option<engine_api::Action> {
    let mut row = row.clone();
    if row.original.is_none() {
        row.addresses
            .retain(|address| draft::address_refusal(address).is_none());
        row.labels.retain(|label| !label.is_empty());
        if (row.kind.sends_on() && row.addresses.is_empty())
            || (row.kind.names_label() && row.labels.is_empty())
        {
            return None;
        }
    }
    model::action_of(&row, folders, vocabulary)
}
