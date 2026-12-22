//! Labels on messages, nested behind one `Intent::MessageLabels` variant (`Intent` is at its
//! line limit). Mirrors the core's `Intent::SetLabels`, `NewLabelOn` and `SearchLabel`.

use uniffi::Enum;

use super::SelectedRow;

/// What the label picker and a label pressed on a row ask the app to do
/// (`docs/labels.md`). Offer them only where `MailcalApp::label_picker` answered.
#[derive(Debug, Clone, PartialEq, Eq, Enum)]
pub enum MessageLabelsIntent {
    /// Put the labels with the ids in `add` on every message of `rows` and take those in `remove`
    /// off. A conversation row applies to each of its messages. The rows show it at once.
    Set {
        /// The rows, all of one account.
        rows: Vec<SelectedRow>,
        /// Label ids to put on.
        add: Vec<String>,
        /// Label ids to take off.
        remove: Vec<String>,
    },
    /// Make a label called `name` on the rows' account and put it on every message of `rows`.
    /// Check the name first with `MailcalApp::check_new_label`.
    NewOn {
        /// The rows, all of one account.
        rows: Vec<SelectedRow>,
        /// The new label's name.
        name: String,
    },
    /// Search for the mail carrying a label, within its account: what a press on a label draws.
    Search {
        /// The account the label belongs to.
        account: String,
        /// The label's id.
        label: String,
    },
}
