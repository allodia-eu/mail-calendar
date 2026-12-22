//! The label picker over rows of one account (`docs/labels.md`, "Applying"): every label with
//! whether the selection carries it, and the one place a new label's name is checked.

use crate::{
    label_name::{LabelNameProblem, LabelNameQuery, check_label_name, label_taking},
    labels::LabelLook,
};

/// Whether the selected messages carry a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum LabelState {
    /// Every selected message carries it.
    On,
    /// None does.
    Off,
    /// Some do, and some do not.
    Mixed,
}

/// One label of the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PickerLabel {
    /// How it looks, and the id a change is made with.
    pub look: LabelLook,
    /// Whether the selection carries it.
    pub state: LabelState,
}

impl PickerLabel {
    /// What pressing the label does: add it to every selected message, unless every one has it
    /// already, in which case remove it from every one. A mixed label is added to the rest.
    #[must_use]
    pub fn adds_on_press(&self) -> bool {
        self.state != LabelState::On
    }
}

/// The picker: the account's labels, in its order, with their state over the selection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelPicker {
    /// The account the labels belong to; a selection over several accounts has no picker.
    pub account: String,
    /// Every label of the account, then any a selected message carries that its list lacks.
    pub labels: Vec<PickerLabel>,
    /// The longest name a new label may have, in characters, where the account has a limit.
    pub max_name_len: Option<usize>,
}

/// The picker over a selection: `listed` are the account's looks, `unlisted` the looks of labels
/// the messages carry that the list lacks, and `carried` the label ids (text) of each selected
/// message.
#[must_use]
pub fn label_picker(
    account: &str,
    listed: &[LabelLook],
    unlisted: &[LabelLook],
    carried: &[Vec<String>],
    max_name_len: Option<usize>,
) -> LabelPicker {
    let state_of = |id: &str| {
        let with = carried
            .iter()
            .filter(|message| message.iter().any(|carried| carried == id))
            .count();
        if with == 0 {
            LabelState::Off
        } else if with == carried.len() {
            LabelState::On
        } else {
            LabelState::Mixed
        }
    };
    let labels = listed
        .iter()
        .chain(
            unlisted
                .iter()
                .filter(|look| !listed.iter().any(|l| l.id == look.id)),
        )
        .map(|look| PickerLabel {
            look: look.clone(),
            state: state_of(&look.id),
        })
        .collect();
    LabelPicker {
        account: account.to_owned(),
        labels,
        max_name_len,
    }
}

/// What a name typed into the picker's New label means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewLabel {
    /// A label to create, under this name.
    Create(String),
    /// A label of that name exists already (ignoring case): this id is applied instead.
    Existing(String),
    /// Refused, for the reason the Settings page gives the same name.
    Refused(LabelNameProblem),
}

/// Checks the name typed into the picker's New label by [`check_label_name`], the check Settings →
/// Labels makes, with one difference: a name an existing label has applies that label.
#[must_use]
pub fn check_new_label(query: &LabelNameQuery<'_>, name: &str) -> NewLabel {
    match check_label_name(query, name, None) {
        Ok(()) => NewLabel::Create(name.to_owned()),
        Err(LabelNameProblem::Taken) => match label_taking(query, name) {
            Some(existing) => NewLabel::Existing(existing.id.clone()),
            None => NewLabel::Refused(LabelNameProblem::Taken),
        },
        Err(problem) => NewLabel::Refused(problem),
    }
}

#[cfg(test)]
#[path = "label_picker_tests.rs"]
mod tests;
