//! Opening a composer: every way into one, answered with the same record.
//!
//! A child of [`super`], whose `impl App` block this one continues.
//!
//! A new message, a reply, a reply to all, a forward and a stored draft each gather what their
//! composer opens with here, and all of them end in the same join ([`super::reopen`]), which is
//! where the composition takes the conversation the message belongs to and the parts its quoted
//! original's pictures came from. Doing that when the composer opens, for every one of them, is
//! what lets a save carry them: a reply saved before it was ever sent is still a reply, and still
//! one when it is resumed (`docs/drafts.md`).

use engine_api::{AccountId, Importance, MessageIdHeader, Provider};
use mailcal_rules::{
    compose::{ComposeKind, Threading},
    forward_subject, reply_subject,
};

use super::{moved::ComposerState, reopen::Opening};
use crate::{
    App, ComposeOpening, CompositionId, QuoteSource, helpers::new_message_id, reference::MessageRef,
};

/// What a composer is opened on.
#[derive(Debug, Clone)]
pub enum ComposeOrigin {
    /// A new message.
    New {
        /// The account it is written from, or `None` for the core to decide: the selected
        /// account, else the default send account, else the first.
        account: Option<AccountId>,
    },
    /// A reply.
    Reply {
        /// The message replied to.
        message: MessageRef,
        /// Whether everyone on it is answered rather than its sender alone.
        all: bool,
    },
    /// A forward, holding the original's files.
    Forward {
        /// The message forwarded.
        message: MessageRef,
    },
    /// A draft already on the server, reopened into a composer that saves over it.
    Draft {
        /// The stored draft.
        message: MessageRef,
    },
    /// A composer already open in another view, moved here with everything it holds: opened into
    /// the composition that view had, which the move keeps (`docs/reading-window.md`).
    Moved {
        /// What the composer it left was holding.
        state: Box<ComposerState>,
    },
}

/// What someone other than the user put in the composer before it opened: a mail link, a share,
/// an assistant's draft. Laid over what the origin opens with, field by field; an empty field
/// leaves the origin's alone. A stored draft opens holding its own body, which a prefill's text
/// does not replace: the body applies only to a composer that opens on none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposePrefill {
    /// The `To` field, comma-joined.
    pub to: String,
    /// The `Cc` field, comma-joined.
    pub cc: String,
    /// The `Bcc` field, comma-joined.
    pub bcc: String,
    /// The subject.
    pub subject: String,
    /// The body, as text: the editor assigns it as text, never as markup.
    pub body_text: String,
    /// Whether the body brings its own sign-off, so the account's signature is not seeded under
    /// it: an assistant's draft, whose author chose how to sign it (`docs/mcp.md`).
    pub signed: bool,
    /// The account to write from, laid over the origin's: an assistant may answer a message in one
    /// account from another.
    pub account: Option<AccountId>,
}

impl<P: Provider> App<P> {
    /// Opens a composer on `origin` into `composition`, and answers with what it opens with.
    ///
    /// `composition` is the host's, minted for the composer it is about to open: the core never
    /// mints one. Opening into an id that is already open replaces what was known about it.
    ///
    /// `staging_directory` is where a forward's or a draft's files are written for the composer to
    /// hold; the host owns what is left in it, as for an attachment opened from the reading view.
    ///
    /// A reply carrying a prefill opens as a new message holding it when the message it answers
    /// cannot be found: the prefill is words someone else wrote (an assistant, a link), and it is
    /// not lost for want of the message they answer. A reply the user started has no such words,
    /// and refuses.
    ///
    /// A moved composer opens into the composition it already had, which is not joined again, and
    /// a prefill has nothing to lay over it: it brings everything it holds.
    ///
    /// # Errors
    ///
    /// A plain error string when the message cannot be resolved, there is no account to compose
    /// from, or, for a draft, when it is not one, its content cannot be read or its files cannot
    /// be staged; and for a moved composer, when `composition` is not open or its document is not
    /// one. Nothing is joined on an error: a composer that opened without a draft's content must
    /// not be one whose next save replaces it.
    pub async fn open_composer(
        &self,
        composition: CompositionId,
        origin: ComposeOrigin,
        prefill: Option<ComposePrefill>,
        staging_directory: &str,
    ) -> Result<ComposeOpening, String> {
        let mut opening = match origin {
            ComposeOrigin::New { account } => self.new_message(account)?,
            ComposeOrigin::Reply { message, all } => match self.reply_to(&message, all).await {
                Ok(opening) => opening,
                Err(err) if prefill.is_some() => {
                    log::info!(
                        "composer: the message a prefilled reply answers cannot be found ({err}); \
                         it opens as a new message"
                    );
                    self.new_message(None)?
                }
                Err(err) => return Err(err),
            },
            ComposeOrigin::Forward { message } => {
                self.forward_of(&message, staging_directory).await?
            }
            ComposeOrigin::Draft { message } => {
                self.stored_draft(&message, staging_directory).await?
            }
            ComposeOrigin::Moved { state } => return self.moved_composer(&composition, *state),
        };
        if let Some(mut prefill) = prefill {
            // An assistant may name an account that sends nothing; the origin's stands then.
            prefill.account = prefill.account.filter(|account| self.is_sender(account));
            lay_over(&mut opening, prefill);
        }
        Ok(self.open_composition(&composition, opening))
    }

    fn new_message(&self, account: Option<AccountId>) -> Result<Opening, String> {
        let account = self
            .sender_or_default(account)
            .ok_or_else(|| "there is no account to write from".to_owned())?;
        Ok(Opening {
            kind: ComposeKind::New,
            ..blank(account, fresh_message_id()?)
        })
    }

    async fn reply_to(&self, message: &MessageRef, all: bool) -> Result<Opening, String> {
        let original = self
            .find_message_in(message)
            .await
            .ok_or_else(|| "message is not available".to_owned())?;
        let recipients = self.reply_recipients_of(message, &original, all).await;
        let (quote, pictures) = self.quoted(message, &original).await;
        Ok(Opening {
            kind: if all {
                ComposeKind::ReplyAll
            } else {
                ComposeKind::Reply
            },
            threading: conversation_of(&original, true),
            pictures,
            to: recipients.to,
            cc: recipients.cc,
            subject: reply_subject(original.envelope.subject.as_deref()),
            quote,
            answering: Some(message.clone()),
            ..blank(message.account.clone(), fresh_message_id()?)
        })
    }

    async fn forward_of(&self, message: &MessageRef, staging: &str) -> Result<Opening, String> {
        let original = self
            .find_message_in(message)
            .await
            .ok_or_else(|| "message is not available".to_owned())?;
        let message_id = fresh_message_id()?;
        let (quote, pictures) = self.quoted(message, &original).await;
        // A forward opens even when its originals cannot be staged, saying so: the words are still
        // worth sending, and the user decides whether to without the files.
        let staged = self.stage_attachments_of(message, &original, staging).await;
        let attachments_failed = staged.is_err();
        Ok(Opening {
            kind: ComposeKind::Forward,
            threading: conversation_of(&original, false),
            pictures,
            subject: forward_subject(original.envelope.subject.as_deref()),
            quote,
            attachments: staged.unwrap_or_default(),
            attachments_failed,
            ..blank(message.account.clone(), message_id)
        })
    }

    /// The message a composer quotes, as the reading view shows it, and the parts its pictures
    /// came from. `None` when its body cannot be read: the composer still opens, quoting nothing,
    /// rather than refusing to answer a message because it is slow to load.
    async fn quoted(
        &self,
        message: &MessageRef,
        original: &engine_api::Message,
    ) -> (Option<QuoteSource>, Vec<engine_api::InlinePart>) {
        let Some(quote) = self.quote_source(message, original).await else {
            return (None, Vec::new());
        };
        let pictures = if quote.body_html.contains("src=\"data:") {
            self.original_inline_parts(message, original).await
        } else {
            Vec::new()
        };
        (Some(quote), pictures)
    }

    /// The message a composer quotes, as the reading view shows it, without the parts its
    /// pictures came from.
    async fn quote_source(
        &self,
        message: &MessageRef,
        original: &engine_api::Message,
    ) -> Option<QuoteSource> {
        let reading = self
            .fetch_reading_of(message.clone(), original.clone())
            .await;
        if reading.load_error {
            return None;
        }
        Some(QuoteSource {
            body_html: reading.html.unwrap_or_default(),
            body_plain: reading.plain.unwrap_or_default(),
            ..quote_headers(original)
        })
    }
}

/// The message a quote names, by its stored headers alone, its body left empty: all a reopened
/// composer needs to complete the attribution its stored quote carries one style of, since the
/// draft holds the quoted body itself. Nothing is fetched, so it works offline.
pub(super) fn quote_headers(original: &engine_api::Message) -> QuoteSource {
    let envelope = &original.envelope;
    QuoteSource {
        from: envelope
            .from
            .first()
            .map_or_else(String::new, crate::reading::format_address),
        // The `Date:` its sender wrote, as Thunderbird's attribution and Outlook's `Sent:` line
        // state it; delivery only when it has none. A message delivered late (an import, a
        // migration, a server that held it) would otherwise be quoted as written that day.
        date: original
            .sent_at
            .or(original.received_at)
            .map_or_else(String::new, mailcal_rules::text::format_instant),
        to: crate::reading::format_addresses(&envelope.to),
        cc: crate::reading::format_addresses(&envelope.cc),
        subject: envelope.subject.clone().unwrap_or_default(),
        body_html: String::new(),
        body_plain: String::new(),
    }
}

/// The conversation a reply or forward of `original` joins: the original's chain followed by the
/// original itself, and for a reply the original as the message it answers. `None` when the
/// original carries no `Message-ID` to name it by.
fn conversation_of(original: &engine_api::Message, answers: bool) -> Option<Threading> {
    let parent = original.envelope.message_id.first()?;
    let mut references = original.envelope.references.clone();
    references.push(parent.clone());
    Some(Threading {
        in_reply_to: answers.then(|| parent.clone()),
        references,
    })
}

fn fresh_message_id() -> Result<MessageIdHeader, String> {
    new_message_id().ok_or_else(|| "could not mint a Message-ID".to_owned())
}

/// A composer holding nothing yet, on `account`.
fn blank(account: AccountId, message_id: MessageIdHeader) -> Opening {
    Opening {
        account,
        message_id,
        key: None,
        kind: ComposeKind::New,
        threading: None,
        pictures: Vec::new(),
        to: String::new(),
        cc: String::new(),
        bcc: String::new(),
        subject: String::new(),
        html: None,
        text: String::new(),
        quote: None,
        attachments: Vec::new(),
        attachments_failed: false,
        seeds_signature: true,
        // A reply or forward starts normal, whatever the original said: its importance is its
        // sender's word about that message, not about this one.
        importance: Importance::Normal,
        answering: None,
        drafted: false,
    }
}

fn lay_over(opening: &mut Opening, prefill: ComposePrefill) {
    let ComposePrefill {
        to,
        cc,
        bcc,
        subject,
        body_text,
        signed,
        account,
    } = prefill;
    if signed {
        opening.seeds_signature = false;
    }
    if let Some(account) = account {
        opening.account = account;
    }
    for (field, value) in [
        (&mut opening.to, to),
        (&mut opening.cc, cc),
        (&mut opening.bcc, bcc),
        (&mut opening.subject, subject),
        (&mut opening.text, body_text),
    ] {
        if !value.trim().is_empty() {
            *field = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use engine_api::UtcDateTime;
    use engine_core::{
        ids::{MailboxId, MessageId},
        mail::Message,
        membership::Memberships,
    };

    use super::quote_headers;

    fn delivered(sent: Option<UtcDateTime>) -> Message {
        let mut message = Message::new(
            MessageId::try_from("m1").unwrap(),
            Memberships::of_one(MailboxId::try_from("inbox").unwrap()),
        );
        message.received_at = Some(UtcDateTime::new(2026, 10, 12, 22, 33, 0).unwrap());
        message.sent_at = sent;
        message
    }

    /// A message written in January and delivered in October is quoted as written in January, as
    /// Thunderbird's attribution and Outlook's `Sent:` line say.
    #[test]
    fn a_quote_is_dated_when_its_message_was_sent() {
        let sent = UtcDateTime::new(2026, 1, 7, 10, 0, 0).unwrap();
        assert_eq!(
            quote_headers(&delivered(Some(sent))).date,
            "2026-01-07T10:00:00Z"
        );
    }

    #[test]
    fn a_message_with_no_date_header_is_quoted_with_its_delivery() {
        assert_eq!(quote_headers(&delivered(None)).date, "2026-10-12T22:33:00Z");
    }
}
