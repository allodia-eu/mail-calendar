//! What Settings → Automatic replies, and the notice that a reply is being sent, ask of the core
//! (`docs/automatic-replies.md`).

use mailcal_viewmodel::automatic_replies::ReplyAudienceView;

/// A change to the form's reply. Applied at once, and written only by Save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomaticReplyChange {
    /// Switches the reply on or off.
    SetEnabled {
        /// Whether it is sent.
        enabled: bool,
    },
    /// Sets the first day, `YYYY-MM-DD`, or none.
    SetFirstDay {
        /// The day.
        date: Option<String>,
    },
    /// Sets the last day, `YYYY-MM-DD`, or none.
    SetLastDay {
        /// The day.
        date: Option<String>,
    },
    /// Sets the subject.
    SetSubject {
        /// As typed.
        subject: String,
    },
    /// Sets the text.
    SetMessage {
        /// As typed.
        text: String,
    },
    /// Sets who gets the reply.
    SetAudience {
        /// One the form offers.
        audience: ReplyAudienceView,
    },
}

/// What Settings → Automatic replies asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomaticRepliesIntent {
    /// The page opened: every account's reply is read again.
    Opened,
    /// Shows another account's reply.
    SelectAccount {
        /// The account's id.
        account: String,
    },
    /// Reads the selected account's reply again.
    Refresh,
    /// Changes the form's reply.
    Change(AutomaticReplyChange),
    /// Writes the form's reply.
    Save,
    /// Puts the form back to the reply as read.
    Discard,
    /// Switches an account's reply off as it was read, from the notice that it is being sent.
    TurnOff {
        /// The account's id.
        account: String,
    },
}
