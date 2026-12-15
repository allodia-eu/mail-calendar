//! What Settings → Labels sends, nested behind one `Intent::Labels` variant as the other families
//! are (`docs/labels.md`). Every intent returns at once: what reaches the store or the network
//! runs off the caller's thread, and the page says what runs and what it came to.

use mailcal_app::labels_page::LabelsIntent as AppIntent;

/// What Settings → Labels asks.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum LabelsIntent {
    /// Send it when the page opens.
    Opened,
    /// Shows another account's labels.
    SelectAccount { account: String },
    /// Reads the selected account's labels again.
    Refresh,
    /// Makes a label. Check the name first (`MailcalApp::label_name_check`); `colour` is one of the
    /// page's, or `None`.
    Create {
        name: String,
        colour: Option<String>,
    },
    /// Gives a label another name; check it first, naming the label.
    Rename { label: String, name: String },
    /// Gives a label another colour, one of the page's, or none.
    Recolour {
        label: String,
        colour: Option<String>,
    },
    /// Removes a label, once the person has confirmed it. The mail stays.
    Delete { label: String },
}

impl From<LabelsIntent> for AppIntent {
    fn from(intent: LabelsIntent) -> Self {
        match intent {
            LabelsIntent::Opened => Self::Opened,
            LabelsIntent::SelectAccount { account } => Self::SelectAccount { account },
            LabelsIntent::Refresh => Self::Refresh,
            LabelsIntent::Create { name, colour } => Self::Create { name, colour },
            LabelsIntent::Rename { label, name } => Self::Rename { label, name },
            LabelsIntent::Recolour { label, colour } => Self::Recolour { label, colour },
            LabelsIntent::Delete { label } => Self::Delete { label },
        }
    }
}
