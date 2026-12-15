//! What Settings → Labels asks of the core (`docs/labels.md`). A label is named by the id its row
//! carries (`LabelLook::id`); an id that names no label of the shown account does nothing, and so
//! does an intent while the page is held.

/// What Settings → Labels asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelsIntent {
    /// The page opened: every account is asked again whether it offers labels, and the selected
    /// account's labels are read again.
    Opened,
    /// Shows another account's labels.
    SelectAccount {
        /// The account's id.
        account: String,
    },
    /// Reads the selected account's labels again.
    Refresh,
    /// Makes a label on the selected account. Check the name first
    /// ([`App::label_name_check`](crate::App::label_name_check)).
    Create {
        /// The whole name, as typed.
        name: String,
        /// `#rrggbb`, one of the page's colours, or `None` for none.
        colour: Option<String>,
    },
    /// Gives a label another name. On an account that keeps names on this device that is all it
    /// does; on Microsoft it tags every item again and the label has a new id when it is done.
    Rename {
        /// The label's id.
        label: String,
        /// The whole new name, as typed.
        name: String,
    },
    /// Gives a label another colour, one of the page's, or none.
    Recolour {
        /// The label's id.
        label: String,
        /// `#rrggbb`, or `None` for none (on this device: the colour derived from the label).
        colour: Option<String>,
    },
    /// Removes a label, once the client has confirmed it. The mail stays.
    Delete {
        /// The label's id.
        label: String,
    },
}
