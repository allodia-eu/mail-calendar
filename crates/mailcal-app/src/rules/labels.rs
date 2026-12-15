//! The labels a rule applies: which of an account's labels a rule on it can name, and how a label
//! a rule names is shown (`docs/mail-rules.md`).

use engine_api::{LabelId, RuleLimit, RuleVocabulary};
use mailcal_viewmodel::{labels::LabelLook, rules::RuleLabel};

/// The labels of `looks` a rule on an account with `vocabulary` can apply: those on the axis the
/// account's rules keep their labels on, which a person may apply (not a keyword the protocol
/// uses itself). None where the account's rules apply no label.
pub(super) fn offered(looks: &[LabelLook], vocabulary: &RuleVocabulary) -> Vec<LabelLook> {
    let Some(axis) = vocabulary.label_axis() else {
        return Vec::new();
    };
    looks
        .iter()
        .filter(|look| {
            look.id
                .parse::<LabelId>()
                .is_ok_and(|id| id.axis() == axis && id.is_applicable())
        })
        .cloned()
        .collect()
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
    looks.iter().find(|look| look.id == id).map_or_else(
        || RuleLabel::unlisted(id),
        |look| RuleLabel::listed(look.clone()),
    )
}
