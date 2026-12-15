//! Labels on messages (`docs/labels.md`): how a label looks on a row and in the reading header,
//! and the picker that applies labels to a selection. Mirrors `mailcal_viewmodel::labels` and
//! `label_picker`.

use mailcal_app::RowRef;
use mailcal_viewmodel::{
    LabelPicker as AppPicker, LabelState as AppState, NewLabel as AppNewLabel,
    PickerLabel as AppPickerLabel, labels::LabelLook as AppLook,
};

use crate::{LabelNameProblem, MailcalApp, SelectedRow, Swatch, row_menu::row_ref};

/// One label as a client draws it, in both themes.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LabelLook {
    /// The label's id in its text form: what a change is sent with and what a press searches.
    pub id: String,
    /// The name to show, whole.
    pub name: String,
    /// Whether the label has a colour of its own. When false the swatches are neutral, and a
    /// client may draw the label as plain text.
    pub coloured: bool,
    /// The colour as a picker selects it, `#rrggbb`; `None` when not `coloured`.
    pub colour: Option<String>,
    /// How to draw it in a light theme.
    pub light: Swatch,
    /// How to draw it in a dark theme.
    pub dark: Swatch,
}

/// Whether the selected messages carry a label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum LabelState {
    /// Every selected message carries it.
    On,
    /// None does.
    Off,
    /// Some do, and some do not.
    Mixed,
}

/// One label of the picker.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PickerLabel {
    /// How it looks, and the id a change is made with.
    pub look: LabelLook,
    /// Whether the selection carries it.
    pub state: LabelState,
    /// What pressing it does: `true` adds it to the messages that lack it, `false` removes it
    /// from every one. Dispatch `Intent::MessageLabels` with `Set` accordingly.
    pub adds_on_press: bool,
}

/// The picker over a selection of one account.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct LabelPicker {
    /// The account the labels belong to.
    pub account: String,
    /// Every label of the account, then any a selected message carries that its list lacks.
    pub labels: Vec<PickerLabel>,
    /// The longest name a new label may have, in characters, where the account has a limit.
    pub max_name_len: Option<u32>,
}

/// What a name typed into the picker's "New label…" means.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum NewLabel {
    /// Make a label under this trimmed name and apply it: dispatch `NewOn`.
    Create {
        /// The name to make it under.
        name: String,
    },
    /// A label of that name exists already: apply this id instead, through `Set`.
    Existing {
        /// The existing label's id.
        id: String,
    },
    /// Refused, for the reason Settings → Labels gives the same name: word it by
    /// `labels_name_*`.
    Refused {
        /// Why.
        problem: LabelNameProblem,
    },
}

#[uniffi::export]
impl MailcalApp {
    /// The label picker over `rows` (`docs/labels.md`, "The picker"). `None` when the rows span
    /// several accounts or their account keeps no labels: offer no Labels item then. Reads which
    /// labels the messages carry from the store, so it **blocks**: ask it off the UI thread
    /// (`docs/waiting.md`, rule 4) and draw the picker when it answers.
    pub fn label_picker(&self, rows: Vec<SelectedRow>) -> Option<LabelPicker> {
        let rows: Vec<RowRef> = rows.into_iter().filter_map(row_ref).collect();
        self.runtime
            .block_on(|| self.app.label_picker(&rows))
            .map(Into::into)
    }

    /// What the name typed into "New label…" means on `account`: the same check Settings → Labels
    /// makes, with an existing label's name applying that label. Read from the labels already
    /// held, without waiting, so a UI thread may ask on each keystroke. `None` for an account
    /// that keeps no labels, or whose labels are being drawn again: ask after the next snapshot.
    pub fn check_new_label(&self, account: String, name: String) -> Option<NewLabel> {
        let account = engine_api::AccountId::try_from(account.as_str()).ok()?;
        self.app
            .check_new_label_held(&account, &name)
            .map(Into::into)
    }

    /// Whether `account` offers labels: whether the reading pane's overflow menu carries Labels.
    /// Answered from what is already loaded, without waiting.
    pub fn labels_offered(&self, account: String) -> bool {
        self.app.labels_offered(&account)
    }
}

impl From<AppLook> for LabelLook {
    fn from(look: AppLook) -> Self {
        Self {
            id: look.id,
            name: look.name,
            coloured: look.coloured,
            colour: look.colour,
            light: look.light.into(),
            dark: look.dark.into(),
        }
    }
}

impl From<AppState> for LabelState {
    fn from(state: AppState) -> Self {
        match state {
            AppState::On => Self::On,
            AppState::Off => Self::Off,
            AppState::Mixed => Self::Mixed,
        }
    }
}

impl From<AppPickerLabel> for PickerLabel {
    fn from(label: AppPickerLabel) -> Self {
        Self {
            adds_on_press: label.adds_on_press(),
            look: label.look.into(),
            state: label.state.into(),
        }
    }
}

impl From<AppPicker> for LabelPicker {
    fn from(picker: AppPicker) -> Self {
        Self {
            account: picker.account,
            labels: picker.labels.into_iter().map(Into::into).collect(),
            max_name_len: picker
                .max_name_len
                .map(|max| u32::try_from(max).unwrap_or(u32::MAX)),
        }
    }
}

impl From<AppNewLabel> for NewLabel {
    fn from(new: AppNewLabel) -> Self {
        match new {
            AppNewLabel::Create(name) => Self::Create { name },
            AppNewLabel::Existing(id) => Self::Existing { id },
            AppNewLabel::Refused(problem) => Self::Refused {
                problem: problem.into(),
            },
        }
    }
}
