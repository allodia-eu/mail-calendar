//! Whether a name may be given to a label (`docs/labels.md`): decided here once, so the page that
//! offers Save and the write that sends it ask the same question.
//!
//! The engine refuses a blank, padded or over-long name and a keyword the protocol uses itself
//! before it queues anything; this adds what only the app knows (the names it reserves for its
//! own use) and what the engine would answer with a conflict or leave to the account (a name
//! another label has, a rename that only changes case on Microsoft).

use engine_core::mail::{LabelAxis, LabelId, LabelRename, LabelSupport, keyword_for_label};

use crate::labels::LabelLook;

/// Why a name cannot be given to a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelNameProblem {
    /// Empty, or only space.
    Blank,
    /// Space at either end.
    Padded,
    /// Longer than the account takes, in characters.
    TooLong {
        /// The longest name it takes.
        max: usize,
    },
    /// Another label of the account has it, ignoring case; on an account that keeps labels as
    /// keywords, another label's keyword is the same one.
    Taken,
    /// The name differs from the label's own in case alone, which Microsoft treats as the same
    /// category.
    CaseOnly,
    /// A name the app uses for its own marking of a message, which an account reads back as that
    /// marking and not as a label.
    Reserved,
    /// The account cannot keep a label of this name: the keyword it would be is too long or one the
    /// protocol uses itself.
    Unusable,
}

/// What a name is checked against.
#[derive(Debug, Clone, Copy)]
pub struct LabelNameQuery<'a> {
    /// What the account lets a person do with its labels.
    pub support: &'a LabelSupport,
    /// Every label of the account as the page shows it.
    pub labels: &'a [LabelLook],
    /// The names the app keeps for its own use, to be refused.
    pub reserved: &'a [String],
    /// The keyword the app marks a drafted reply with, to be refused on an account that keeps
    /// labels as keywords.
    pub reserved_keyword: &'a str,
    /// How a name this device keeps is tidied before it is stored. A name it would change is
    /// refused, so the check and the stored name are one. `None` where the account keeps the name.
    pub tidy: Option<fn(&str) -> String>,
}

/// The label whose name `name` is, or whose keyword it would mint: the one a refusal of
/// [`LabelNameProblem::Taken`] names.
#[must_use]
pub(crate) fn label_taking<'a>(query: &LabelNameQuery<'a>, name: &str) -> Option<&'a LabelLook> {
    let lower = name.to_lowercase();
    let minted = (query.support.axis == LabelAxis::Keyword)
        .then(|| keyword_for_label(name).ok())
        .flatten()
        .map(|keyword| LabelId::Keyword(keyword).to_string());
    query
        .labels
        .iter()
        .find(|label| label.name.to_lowercase() == lower || Some(&label.id) == minted.as_ref())
}

/// Checks `name` for a new label, or for the label `renaming` (its id) when given. A name equal to
/// the label's own is no change and passes.
///
/// # Errors
///
/// The first [`LabelNameProblem`] the name has.
pub fn check_label_name(
    query: &LabelNameQuery<'_>,
    name: &str,
    renaming: Option<&str>,
) -> Result<(), LabelNameProblem> {
    let support = query.support;
    let own = renaming.and_then(|id| query.labels.iter().find(|label| label.id == id));
    if own.is_some_and(|own| own.name == name) {
        return Ok(());
    }
    if name.trim().is_empty() {
        return Err(LabelNameProblem::Blank);
    }
    if name.trim() != name {
        return Err(LabelNameProblem::Padded);
    }
    if let Some(max) = support.max_name_len
        && name.chars().count() > max
    {
        return Err(LabelNameProblem::TooLong { max });
    }
    // A rename on such an account changes the name this device shows and mints no keyword.
    let minted = if support.axis == LabelAxis::Keyword && renaming.is_none() {
        let keyword = keyword_for_label(name)
            .ok()
            .filter(LabelId::is_label_keyword)
            .ok_or(LabelNameProblem::Unusable)?;
        if keyword.as_str() == query.reserved_keyword {
            return Err(LabelNameProblem::Reserved);
        }
        Some(LabelId::Keyword(keyword).to_string())
    } else {
        None
    };
    if let Some(tidy) = query.tidy
        && support.rename == LabelRename::OnDevice
        && tidy(name) != name
    {
        return Err(LabelNameProblem::Unusable);
    }
    let lower = name.to_lowercase();
    if query
        .reserved
        .iter()
        .any(|reserved| reserved.to_lowercase() == lower)
    {
        return Err(LabelNameProblem::Reserved);
    }
    if let Some(own) = own
        && support.rename == LabelRename::Retag
        && own.name.to_lowercase() == lower
    {
        return Err(LabelNameProblem::CaseOnly);
    }
    let taken = query
        .labels
        .iter()
        .filter(|label| Some(label.id.as_str()) != renaming)
        .any(|label| label.name.to_lowercase() == lower || Some(&label.id) == minted.as_ref());
    if taken {
        return Err(LabelNameProblem::Taken);
    }
    Ok(())
}

#[cfg(test)]
#[path = "label_name_tests.rs"]
mod tests;
