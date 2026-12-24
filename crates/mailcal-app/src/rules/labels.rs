//! The labels a rule applies: which of an account's labels a rule on it can name, and how a label
//! a rule names is shown (`docs/mail-rules.md`).

use engine_api::{LabelId, RuleLimit, RuleVocabulary};
use mailcal_account::DRAFTED_REPLY_KEYWORD;
use mailcal_rules::{labels::LabelLook, mail_rules::RuleLabel};

/// The labels of `looks` a rule on an account with `vocabulary` can apply: those on the axis the
/// account's rules keep their labels on, which a person may apply (not a keyword the protocol
/// uses itself, nor a label standing for what the app marks a drafted reply with, which the
/// account's writer refuses). None where the account's rules apply no label.
pub(super) fn offered(looks: &[LabelLook], vocabulary: &RuleVocabulary) -> Vec<LabelLook> {
    let Some(axis) = vocabulary.label_axis() else {
        return Vec::new();
    };
    let reserved: Vec<String> = crate::labels_page::reserved_names()
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    looks
        .iter()
        .filter(|look| {
            let own = look.id == format!("keyword:{DRAFTED_REPLY_KEYWORD}")
                || reserved.contains(&look.name.to_lowercase());
            !own && look
                .id
                .parse::<LabelId>()
                .is_ok_and(|id| id.axis() == axis && id.is_applicable())
        })
        .cloned()
        .collect()
}

/// Whether `one` and `other` name the same label: the same id, or on Outlook's axis the same
/// category name ignoring case, as Outlook matches it.
pub(super) fn same(one: &str, other: &str) -> bool {
    match (one.parse::<LabelId>(), other.parse::<LabelId>()) {
        (Ok(LabelId::Category(one)), Ok(LabelId::Category(other))) => one.same_name(other.as_str()),
        _ => one == other,
    }
}

/// Whether a row holding `held` may take another label: the account's rules apply more than one
/// to a message, and a label of `offered` (ids) is not on the row yet. One function for the
/// editor's `can_add_label` and the change that adds a picker.
pub(super) fn can_add(held: &[String], offered: &[String], one_per_rule: bool) -> bool {
    !one_per_rule
        && offered
            .iter()
            .any(|label| !held.iter().any(|held| same(held, label)))
}

/// The first label of `offered`, as the engine's id: what the editor probes the account's rules
/// with.
pub(super) fn sample(offered: &[LabelLook]) -> Option<LabelId> {
    offered.iter().find_map(|look| look.id.parse().ok())
}

/// Whether a rule on an account with `vocabulary` applies at most one label: the account keeps
/// a label as one of its folders, and a rule holds one (Gmail).
pub(super) fn one_per_rule(vocabulary: &RuleVocabulary) -> bool {
    vocabulary.has_limit(RuleLimit::OneFolderPerRule)
}

/// The label `id` names, as `looks` (every label the account lists) draw it, or by its id's text
/// where the account does not list it.
pub(super) fn shown(id: &str, looks: &[LabelLook]) -> RuleLabel {
    if id.is_empty() {
        return RuleLabel::none();
    }
    looks.iter().find(|look| same(&look.id, id)).map_or_else(
        || RuleLabel::unlisted(id),
        |look| RuleLabel::listed(look.clone()),
    )
}
