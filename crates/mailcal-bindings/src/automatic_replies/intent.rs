//! What Settings → Automatic replies sends, nested behind one `Intent::AutomaticReplies` variant
//! as the other families are (`docs/automatic-replies.md`). Every intent returns at once: what
//! reaches the network runs off the caller's thread, and the page says what runs and what it came
//! to.

use mailcal_app::automatic_replies::{
    AutomaticRepliesIntent as AppIntent, AutomaticReplyChange as AppChange,
};

use super::records::{AutomaticReplyAudience, AutomaticReplyBound};

/// One change to the form, sent as it is made; written only by Save.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyChange {
    SetEnabled {
        enabled: bool,
    },
    /// `YYYY-MM-DD`, or `None` for no moment at that end; the time stays. The day already shown
    /// changes nothing.
    SetDate {
        bound: AutomaticReplyBound,
        date: Option<String>,
    },
    /// `HH:MM` on the 24-hour clock; the day stays. The time already shown changes nothing.
    SetTime {
        bound: AutomaticReplyBound,
        time: String,
    },
    SetSubject {
        subject: String,
    },
    /// The editor's HTML (`signatureBody()`'s `body_html`), sent once its revision moved past the
    /// one read after it was seeded; the core sanitises it. The HTML the editor was given changes
    /// nothing.
    SetMessage {
        html: String,
        /// The `message.seed` the editor last loaded; a message from an older one is ignored.
        seed: u64,
    },
    /// One the form's audience picker offers.
    SetAudience {
        audience: AutomaticReplyAudience,
    },
}

/// What Settings → Automatic replies, and the notice that a reply is being sent, ask.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticRepliesIntent {
    /// Shows another account's reply; refused while the picker is held.
    SelectAccount {
        account: String,
    },
    /// Reads the selected account's reply again.
    Refresh,
    Change {
        change: AutomaticReplyChange,
    },
    /// Writes the form's reply; refused while `save` is not enabled.
    Save,
    /// Puts the form back to the reply as read.
    Discard,
    /// Switches `account`'s reply off as it was read: the notice's `TurnOffAutomaticReplies`.
    TurnOff {
        account: String,
    },
}

impl From<AutomaticReplyChange> for AppChange {
    fn from(change: AutomaticReplyChange) -> Self {
        match change {
            AutomaticReplyChange::SetEnabled { enabled } => Self::SetEnabled { enabled },
            AutomaticReplyChange::SetDate { bound, date } => Self::SetDate {
                bound: bound.into(),
                date,
            },
            AutomaticReplyChange::SetTime { bound, time } => Self::SetTime {
                bound: bound.into(),
                time,
            },
            AutomaticReplyChange::SetSubject { subject } => Self::SetSubject { subject },
            AutomaticReplyChange::SetMessage { html, seed } => Self::SetMessage { html, seed },
            AutomaticReplyChange::SetAudience { audience } => Self::SetAudience {
                audience: audience.into(),
            },
        }
    }
}

impl From<AutomaticRepliesIntent> for AppIntent {
    fn from(intent: AutomaticRepliesIntent) -> Self {
        match intent {
            AutomaticRepliesIntent::SelectAccount { account } => Self::SelectAccount { account },
            AutomaticRepliesIntent::Refresh => Self::Refresh,
            AutomaticRepliesIntent::Change { change } => Self::Change(change.into()),
            AutomaticRepliesIntent::Save => Self::Save,
            AutomaticRepliesIntent::Discard => Self::Discard,
            AutomaticRepliesIntent::TurnOff { account } => Self::TurnOff { account },
        }
    }
}

impl From<AutomaticReplyBound> for mailcal_viewmodel::automatic_replies::ReplyBound {
    fn from(bound: AutomaticReplyBound) -> Self {
        match bound {
            AutomaticReplyBound::Start => Self::Start,
            AutomaticReplyBound::End => Self::End,
        }
    }
}
