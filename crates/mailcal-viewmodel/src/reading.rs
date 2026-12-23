//! The reading-view snapshot: the displayable body of the one open message.

use engine_api::{Importance, UtcDateTime};
use mailcal_rules::avatar::Avatar;

use crate::invitation::InvitationCard;

/// One downloadable attachment shown below an open message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AttachmentRow {
    /// Message-scoped attachment id; pass it back to the core to save/download this part.
    pub id: u32,
    /// Suggested display/download file name.
    pub file_name: String,
    /// Media type, e.g. `application/pdf`.
    pub media_type: String,
    /// Decoded byte length.
    pub size: u64,
    /// Whether opening it shows it as a message in a reading window of its own, rather than
    /// handing it to the system: a forwarded message or a saved `.eml`. The engine still decides
    /// from its bytes when it opens.
    pub opens_as_message: bool,
}

/// A person an open message names, with the name and the address apart, for a header that shows
/// people by name and keeps their addresses for the details.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailPerson {
    /// The display name the header carried, trimmed; empty when it carried none, and a client
    /// then names the person by `address`.
    pub name: String,
    /// The address.
    pub address: String,
}

/// The answer a phone's reply button gives, the others waiting behind its chevron.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DefaultReply {
    /// A plain reply: what a message gets until its recipients are known, and whenever reply-all
    /// would reach no one more.
    #[default]
    Reply,
    /// Reply-all, when it would reach someone a plain reply does not, the account's own address
    /// never counting as someone more.
    ReplyAll,
}

/// Where an open message came from, which decides what the reading view offers on it
/// (`docs/reading-actions.md`). The core sets it; a client hides what an origin does not offer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReadingOrigin {
    /// A message in one of the person's mailboxes: every action the reading view has.
    #[default]
    Mailbox,
    /// A message file the person opened, such as a saved `.eml`: no account, folder or server
    /// is behind it, so it offers Print and its attachments, and nothing that replies to it,
    /// moves it, marks it or files it.
    File,
}

/// An immutable snapshot of an open message's body for a host to render.
///
/// `html` is **already sanitised**: the product core strips the engine's raw, hostile
/// `text/html` to a safe, inert subset (scripts, event handlers, and frames removed) while
/// **preserving presentational CSS**, and flags remote references in `has_remote_images`.
/// A host must not render `html` directly: wrap it with `engine_html::render_document`
/// (FFI `render_message_html`), which is the security boundary; its strict CSP blocks
/// scripts and, by default, every remote load (so remote images don't load until the user
/// opts in). Render the result in a WebView with scripting off and navigation blocked, or
/// fall back to `plain`. Both `None` means no text body, or the source could not be fetched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadingSnapshot {
    /// The provider key of the message this body is for, so a host can match it to the
    /// row it opened and ignore a stale snapshot (the default is the empty key, before
    /// any message has been opened).
    pub key: String,
    /// The account the message is in: a key is only the account's own, so a change to a message
    /// finds the readers showing it by both. Not part of what a client draws.
    pub account: String,
    /// The subject, empty when the message has none. Shown as the reading header's title, so a
    /// message opened without a list row behind it (a notification tap the list does not hold
    /// yet) still gets its title once the body lands, as it gets its sender.
    pub subject: String,
    /// The sender, formatted for display (`Name <email>`, or bare `email` when the header
    /// carried no name); empty when there's no sender. Shown in the reading header: the full
    /// `Name <email>`, unlike the list row's name-only [`mailcal_rules::FlatRow::from`].
    pub from: String,
    /// The sender's monogram, colour and photo, beside the sender in the reading header.
    pub avatar: Avatar,
    /// The `To` recipients, formatted for display (`Name <email>` or bare `email`) and
    /// comma-joined; empty when none. Shown in the reading header.
    pub to: String,
    /// The `Cc` recipients, formatted and comma-joined; empty when none.
    pub cc: String,
    /// The `Bcc` recipients, formatted and comma-joined; empty when none. Present only for a
    /// message whose stored copy carries a `Bcc` header; i.e. the sender's own Sent/Drafts
    /// copy: so the sender can see whom they Bcc'd; a received message never carries it.
    pub bcc: String,
    /// The sender of `from`, name and address apart (both empty when there's no sender).
    pub sender: MailPerson,
    /// Who actually sent the message, when its `Sender` header names another address than the
    /// `From` one (case aside): the header then reads "sender on behalf of from". `None` for a
    /// message without a `Sender`, or with one equal to the `From`, on every provider.
    pub sent_by: Option<MailPerson>,
    /// The people of `to`, in the header's order, name and address apart.
    pub to_people: Vec<MailPerson>,
    /// The people of `cc`, as [`Self::to_people`].
    pub cc_people: Vec<MailPerson>,
    /// The people of `bcc`, as [`Self::to_people`].
    pub bcc_people: Vec<MailPerson>,
    /// The answer a phone's reply button gives (`docs/reading-actions.md`).
    pub default_reply: DefaultReply,
    /// The sanitised HTML body, when the message carries an HTML part. Presentational CSS
    /// is preserved; a host renders this via `engine_html::render_document` (which wraps it
    /// in a strict-CSP document) inside a WebView with scripting off and navigation blocked.
    pub html: Option<String>,
    /// The plain-text body, when the message carries one.
    pub plain: Option<String>,
    /// Whether the HTML references a remote resource (a remote image or CSS background) that
    /// is blocked by default. When `true`, a host offers a "load remote images" confirmation
    /// and, on accept, re-renders with `render_message_html(.., load_remote_images = true)`.
    pub has_remote_images: bool,
    /// Whether the body could not be **fetched** (provider/network error), as distinct from
    /// a message that genuinely has no body (`html`/`plain` both `None`, `load_error` false).
    /// A host shows a "couldn't load; retry" affordance for the former, not the latter.
    pub load_error: bool,
    /// Downloadable attachments decoded from the message source. Empty when none or when the
    /// body failed to load.
    ///
    /// A meeting invitation's `text/calendar` payload is deliberately **not** here: it is an
    /// alternative body part, consumed into [`Self::invitation`], and showing it as a file
    /// would put a paperclip on every invitation that nobody sent. A calendar file the sender
    /// explicitly *attached* (Gmail's duplicate `invite.ics`, a published `.ics`) still appears.
    pub attachments: Vec<AttachmentRow>,
    /// The meeting-invitation card, when this message carries an iTIP scheduling object that
    /// warrants one; `None` for ordinary mail.
    ///
    /// A host draws it **above** the body. Its text fields are attacker-controlled plain text;
    /// see [`crate::invitation::InvitationCard`].
    pub invitation: Option<InvitationCard>,
    /// The labels the message carries, every one, in the account's order (`docs/labels.md`). A
    /// header draws them all; the row's three and "+N" are the list's.
    pub labels: Vec<mailcal_rules::labels::LabelLook>,
    /// The importance banner above the body: the importance the sender stated, when it is not
    /// normal (`docs/importance.md`). `None` draws no banner. Set by [`importance_banner`].
    pub importance_banner: Option<Importance>,
    /// Where the message came from: a mailbox, or a file opened from outside the app.
    pub origin: ReadingOrigin,
    /// The message's date in the form a list row carries it ([`reading_date`]), for a reader
    /// with no row behind it: set for a message from a file, empty for a mailbox message, whose
    /// header takes its row's date.
    pub date: String,
    /// The open for [`Self::key`] is still running, and has been long enough to be worth
    /// saying so: a host shows its loading indicator, and only then.
    ///
    /// There is no body on a snapshot carrying this; it exists to announce a wait, not to
    /// deliver anything. A host that has no snapshot for the key it opened is in the *same*
    /// state, minus the announcement, and draws the body area empty; the header it already has
    /// from the list row keeps the pane from reading as broken. The core decides when a wait
    /// has gone on long enough, so the answer is the same on every platform and a fast open
    /// never flashes a spinner it immediately takes away.
    pub pending: bool,
}

/// The banner an open message carries for the importance its sender stated: one for high and
/// one for low, as Outlook draws them, and none for normal, which is what a message that states
/// nothing is.
#[must_use]
pub fn importance_banner(importance: Importance) -> Option<Importance> {
    (!importance.is_normal()).then_some(importance)
}

/// A message's date in the form a list row carries it; empty when there is none.
#[must_use]
pub fn reading_date(instant: Option<UtcDateTime>) -> String {
    instant.map_or_else(String::new, crate::view_rows::format_instant)
}

/// How many people of one header line (To, Cc or Bcc) are drawn before the rest fold into one
/// "+N more" target. Ten keeps a line to about two rows on a typical pane.
pub const PEOPLE_SHOWN: usize = 10;

/// How a header line of `count` people is drawn: how many are shown, and how many fold into the
/// "+N more" target that expands the line in place. Nothing folds unless at least two would, as
/// "+1 more" saves nothing over the person.
#[must_use]
pub fn people_fold(count: usize) -> (usize, usize) {
    if count <= PEOPLE_SHOWN + 1 {
        (count, 0)
    } else {
        (PEOPLE_SHOWN, count - PEOPLE_SHOWN)
    }
}

#[cfg(test)]
mod people_fold_tests {
    use super::{PEOPLE_SHOWN, people_fold};

    #[test]
    fn a_short_line_shows_everyone() {
        assert_eq!(people_fold(0), (0, 0));
        assert_eq!(people_fold(PEOPLE_SHOWN), (PEOPLE_SHOWN, 0));
    }

    #[test]
    fn one_person_over_the_limit_is_shown_rather_than_folded() {
        assert_eq!(people_fold(PEOPLE_SHOWN + 1), (PEOPLE_SHOWN + 1, 0));
    }

    #[test]
    fn a_long_line_folds_the_rest() {
        assert_eq!(people_fold(PEOPLE_SHOWN + 2), (PEOPLE_SHOWN, 2));
        assert_eq!(people_fold(500), (PEOPLE_SHOWN, 490));
    }
}

#[cfg(test)]
mod importance_tests {
    use engine_api::Importance;

    use super::importance_banner;

    #[test]
    fn only_a_stated_importance_carries_a_banner() {
        assert_eq!(importance_banner(Importance::High), Some(Importance::High));
        assert_eq!(importance_banner(Importance::Low), Some(Importance::Low));
        assert_eq!(importance_banner(Importance::Normal), None);
    }
}
