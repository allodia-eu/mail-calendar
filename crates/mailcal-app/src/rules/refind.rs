//! Finding the rule being edited again in rules read since the editor opened (`docs/mail-rules.md`
//! rule 21): by what it says, then by what it does whatever it is called and whether it runs,
//! then by its name; and before anything is added as new, whether what is being saved is there
//! already, as it is after a write that was made and answered as a failure.

use engine_core::rules::MailRule;

use super::{Editor, Listed, model};

/// Where the editor's rule is in a listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Found {
    /// At this position; `changed` when it was changed elsewhere since it was read.
    At { index: usize, changed: bool },
    /// What is being saved is there already.
    Saved,
    /// The editor makes a new rule.
    New,
    /// The rule it edited was removed elsewhere.
    Gone,
}

/// Where `editor`'s rule is in `listed`, the rule `saving` being what Save would write.
pub(super) fn locate(editor: &Editor, listed: &Listed, saving: Option<&MailRule>) -> Found {
    let rules = &listed.set.rules;
    if editor.base.serial == listed.serial {
        return editor.editing.map_or(Found::New, |index| Found::At {
            index,
            changed: false,
        });
    }
    if let Some(saving) = saving
        && rules.iter().any(|read| model::same_rule(read, saving))
    {
        return Found::Saved;
    }
    let Some(original) = editor
        .original
        .as_ref()
        .filter(|_| editor.editing.is_some())
    else {
        return Found::New;
    };
    let at = |matches: &dyn Fn(&MailRule) -> bool| rules.iter().position(matches);
    if let Some(index) = at(&|read| model::same_rule(read, original)) {
        return Found::At {
            index,
            changed: false,
        };
    }
    // Switched off or renamed elsewhere is the same rule; so is one that kept its name.
    let loosely = at(&|read| read.body == original.body)
        .or_else(|| at(&|read| original.name.is_some() && read.name == original.name));
    loosely.map_or(Found::Gone, |index| Found::At {
        index,
        changed: true,
    })
}
