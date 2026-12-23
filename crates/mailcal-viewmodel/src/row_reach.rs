//! Which messages an action on a mailbox-list row reaches (`docs/row-actions.md`).
//!
//! A conversation row stands for several messages, and an action on it reaches some of them:
//! Reply answers the newest, Flag marks the newest one received, marking read touches only what
//! was received. The table lives here, once, because two callers must agree on it: the row menu,
//! which reads it off the snapshot to label and enable its items, and the batch write, which
//! reads it off the store's thread index when the action lands. A message row reaches itself.
//!
//! Only reading a stored message needs the engine facade; the table itself builds without it.

#[cfg(feature = "engine")]
use engine_api::{Keyword, MailListRow, SystemKeyword};
use engine_core::ids::MailboxId;

/// What a message is to the account holding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum MessageKind {
    /// Somebody else's message to this account.
    Received,
    /// The account owner's own message, sent.
    Sent,
    /// The account owner's own message, written and not sent.
    Draft,
}

#[cfg(feature = "engine")]
impl MessageKind {
    /// The kind of a stored message: a draft by the engine's draft keyword, which every
    /// transport's own tell is normalised onto; otherwise sent when `outgoing` (its `From` is
    /// the owner's address, which only the app knows), else received.
    #[must_use]
    pub fn of(row: &MailListRow, outgoing: bool) -> Self {
        if is_draft(row) {
            Self::Draft
        } else if outgoing {
            Self::Sent
        } else {
            Self::Received
        }
    }
}

/// Whether a stored message carries the engine's draft keyword.
#[cfg(feature = "engine")]
pub(crate) fn is_draft(row: &MailListRow) -> bool {
    row.keywords
        .contains(&Keyword::system(SystemKeyword::Draft))
}

/// One action a row menu offers, listed in the order every menu lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum RowAction {
    /// Open the message in the reading pane; a draft resumes in a composer.
    Open,
    /// Open the message in a reading window of its own (desktops only).
    OpenInWindow,
    /// Reply to the sender.
    Reply,
    /// Reply to everyone on the message.
    ReplyAll,
    /// Forward the message.
    Forward,
    /// Mark read.
    MarkRead,
    /// Mark unread.
    MarkUnread,
    /// Flag.
    Flag,
    /// Clear the flag.
    Unflag,
    /// Report as junk, which files it under Junk.
    MarkAsSpam,
    /// Report as not junk, which files it back in the Inbox.
    MarkAsNotSpam,
    /// Move to a folder the user picks.
    MoveToFolder,
    /// Move to the account's Archive.
    Archive,
    /// Move to the account's Trash.
    Delete,
    /// Delete for good: what Delete is once everything it takes is in Trash already, or on an
    /// account with no Trash. Never offered beside Delete, and it always asks first.
    PermanentlyDelete,
    /// Make a mail rule from the message's sender and folder (`docs/mail-rules.md`). Offered only
    /// on one row, and only where the message's account offers rules.
    CreateRule,
    /// Choose the labels the message carries, or the rows' messages together
    /// (`docs/labels.md`). Offered only where the account offers labels, and over rows of one
    /// account. A conversation row reaches every message on it.
    Labels,
}

/// One message of a conversation, as much of it as deciding an action's reach needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// What the message is to its account.
    pub kind: MessageKind,
    /// Whether it is unread.
    pub unread: bool,
    /// Whether it is flagged.
    pub flagged: bool,
}

/// The positions in `members` (a conversation, **newest first**) that a read or flag action on
/// the whole conversation reaches.
///
/// - **Mark read / unread** reach every received message. The owner's own messages carry no read
///   state anyone asked about, and marking a Sent copy unread would bold a row for mail nobody has
///   to read.
/// - **Flag** reaches the newest received message, the one a follow-up is about; a conversation
///   holding nothing received flags its newest message.
/// - **Unflag** reaches every flagged message, so nothing stays flagged behind a collapsed row and
///   the row's label turns back to Flag.
///
/// Any other action is not a keyword edit and reaches every message; what a *move* leaves
/// behind is [`stays_put`](crate::stays_put)'s.
#[must_use]
pub fn conversation_reach(action: RowAction, members: &[Member]) -> Vec<usize> {
    let positions = 0..members.len();
    match action {
        RowAction::MarkRead | RowAction::MarkUnread => positions
            .filter(|&at| members[at].kind == MessageKind::Received)
            .collect(),
        RowAction::Flag => flag_target(members).into_iter().collect(),
        RowAction::Unflag => positions.filter(|&at| members[at].flagged).collect(),
        _ => positions.collect(),
    }
}

/// The message Flag marks on a conversation (newest first): its newest received message, else
/// its newest message.
#[must_use]
pub fn flag_target(members: &[Member]) -> Option<usize> {
    members
        .iter()
        .position(|member| member.kind == MessageKind::Received)
        .or_else(|| (!members.is_empty()).then_some(0))
}

/// Where one account's moves land, and which of its folders a conversation's move leaves alone.
///
/// Resolved by [`account_places`](crate::account_places) with the rule the write itself uses
/// (RFC 6154 role, then the conventional name), so a menu item the snapshot enables is one the
/// write will act on. Not a client concern, and not carried across the FFI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountPlaces {
    /// The account these folders belong to.
    pub account: String,
    /// The Inbox, where not-junk files a message.
    pub inbox: Option<MailboxId>,
    /// The Archive.
    pub archive: Option<MailboxId>,
    /// The Trash.
    pub trash: Option<MailboxId>,
    /// The Junk folder.
    pub junk: Option<MailboxId>,
    /// The Sent folders: a conversation's move takes nothing out of them.
    pub kept: Vec<MailboxId>,
    /// The folders other than Trash a message can be filed in beside it. Empty where the account's
    /// folders are its labels, which a message in Trash keeps until it is destroyed.
    pub beside_trash: Vec<MailboxId>,
    /// The Trash that a delete for good only takes a message out of while any other mailbox holds
    /// it too: the one the server itself calls Trash. `None` where such a delete takes the message
    /// from everywhere, on an account whose folders are its labels or whose server names no Trash,
    /// and where that is not known.
    pub purge_leaves: Option<MailboxId>,
}

impl AccountPlaces {
    /// Whether a message filed in the folders keyed `filed` is already where a move to
    /// `destination` leaves it. A move to Trash takes a message out of every other folder, so one
    /// that is in Trash and in another folder is not there yet.
    #[must_use]
    pub fn settled_in<'a>(
        &self,
        mut filed: impl Iterator<Item = &'a str> + Clone,
        destination: &MailboxId,
    ) -> bool {
        let there = filed
            .clone()
            .any(|folder| folder == destination.key().as_str());
        let beside_trash = |folder: &str| {
            self.beside_trash
                .iter()
                .any(|place| place.key().as_str() == folder)
        };
        there && !(self.trash.as_ref() == Some(destination) && filed.any(beside_trash))
    }
}
