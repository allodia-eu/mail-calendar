//! Finding the rule being edited again in rules read since the editor opened (`docs/mail-rules.md`
//! rule 21): by what it says, then by what it does whatever it is called and whether it runs,
//! then by its name; and whether what is being saved is there already, as it is after a write that
//! was made and answered as a failure.

use engine_api::MailRule;

use super::{Editor, Listed, model};

/// Where the editor's rule is in a listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Found {
    /// At this position; `changed` when it was changed elsewhere since it was read.
    At { index: usize, changed: bool },
    /// What is being saved is there, put there since the editor's rules were read.
    Saved,
    /// The editor makes a new rule.
    New,
    /// The rule it edited was removed elsewhere, or cannot be told from another.
    Gone,
}

/// Where `editor`'s rule is in `listed`, the rule `saving` being what Save would write.
pub(super) fn locate(editor: &Editor, listed: &Listed, saving: Option<&MailRule>) -> Found {
    let rules = &listed.set.rules;
    let base = &editor.base.set.rules;
    if editor.base.serial == listed.serial {
        return editor.editing.map_or(Found::New, |index| Found::At {
            index,
            changed: false,
        });
    }
    let original = editor
        .original
        .as_ref()
        .filter(|_| editor.editing.is_some());
    // Saved only where the listing gained a copy of it, and an edited rule is gone as it was.
    if let Some(saving) = saving
        && count(rules, saving) > count(base, saving)
        && original.is_none_or(|original| count(rules, original) < count(base, original))
    {
        return Found::Saved;
    }
    let (Some(original), Some(at)) = (original, editor.editing) else {
        return Found::New;
    };
    // One of several copies gone elsewhere cannot say which: removed, so no twin is written over.
    let copies = count(rules, original);
    if copies > 0 && copies < count(base, original) {
        return Found::Gone;
    }
    if let Some(index) = nearest(rules, at, |read| model::same_rule(read, original)) {
        return Found::At {
            index,
            changed: false,
        };
    }
    // A rule that is another unchanged rule of the editor's listing is that rule, not this one.
    let another = |read: &MailRule| {
        base.iter()
            .enumerate()
            .any(|(index, kept)| index != at && model::same_rule(read, kept))
    };
    let body = nearest(rules, at, |read| {
        read.body == original.body && !another(read)
    });
    let name = || {
        nearest(rules, at, |read| {
            original.name.is_some() && read.name == original.name && !another(read)
        })
    };
    match body.map_or_else(name, Some) {
        Some(index) => Found::At {
            index,
            changed: true,
        },
        None => Found::Gone,
    }
}

/// How many of `rules` say what `rule` says.
pub(super) fn count(rules: &[MailRule], rule: &MailRule) -> usize {
    rules
        .iter()
        .filter(|read| model::same_rule(read, rule))
        .count()
}

/// The position nearest `at` of the one rule `matches` answers for there; `None` where none, or
/// where two are as near, which cannot be told apart.
pub(super) fn nearest(
    rules: &[MailRule],
    at: usize,
    matches: impl Fn(&MailRule) -> bool,
) -> Option<usize> {
    let mut found: Vec<(usize, usize)> = rules
        .iter()
        .enumerate()
        .filter(|(_, read)| matches(read))
        .map(|(index, _)| (index.abs_diff(at), index))
        .collect();
    found.sort_unstable();
    match found.as_slice() {
        [] => None,
        [(_, index)] => Some(*index),
        [(near, index), (next, _), ..] => (near != next).then_some(*index),
    }
}
