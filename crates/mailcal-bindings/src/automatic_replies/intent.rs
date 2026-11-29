//! What Settings → Automatic replies sends, nested behind one `Intent::AutomaticReplies` variant
//! as the other families are (`docs/automatic-replies.md`). Every intent returns at once: what
//! reaches the network runs off the caller's thread, and the page says what runs and what it came
//! to.

use mailcal_app::automatic_replies::{
    AutomaticRepliesIntent as AppIntent, AutomaticReplyChange as AppChange,
};

use super::records::AutomaticReplyAudience;

/// One change to the form, sent as it is made; written only by Save.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AutomaticReplyChange {
    SetEnabled {
        enabled: bool,
    },
    /// `YYYY-MM-DD`, or `None` for no first day. The day already shown changes nothing, so a
    /// time kept from elsewhere stays.
    SetFirstDay {
        date: Option<String>,
    },
    /// `YYYY-MM-DD`, or `None` for no last day.
    SetLastDay {
        date: Option<String>,
    },
    SetSubject {
        subject: String,
    },
    /// The text as typed; the text already shown changes nothing, so a reply held with
    /// formatting keeps it.
    SetMessage {
        text: String,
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
            AutomaticReplyChange::SetFirstDay { date } => Self::SetFirstDay { date },
            AutomaticReplyChange::SetLastDay { date } => Self::SetLastDay { date },
            AutomaticReplyChange::SetSubject { subject } => Self::SetSubject { subject },
            AutomaticReplyChange::SetMessage { text } => Self::SetMessage { text },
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
