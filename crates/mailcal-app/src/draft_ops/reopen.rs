//! Joining a composition to the message its composer opens on: the one step every way into a
//! composer ends with ([`super::open`], and the Outbox's Edit, [`super::from_outbox`]).
//!
//! A child of [`super`], whose `impl App` block this one continues.
//!
//! **Everything the composer does not open with, its next save deletes** (`docs/drafts.md`). So
//! the composer is handed all of the message the editor can hold, and the composition keeps what
//! the editor cannot: the conversation the message belongs to, and the parts its quoted original's
//! pictures came from. Both are put back on every save and on the send, which is what makes a reply
//! saved, closed and resumed the same reply it was when it opened.

use std::sync::Arc;

use engine_api::{
    AccountId, Draft, Importance, InlinePart, MessageIdHeader, Provider, ProviderKey,
};
use mailcal_rules::compose::{ComposeKind, Threading};

use super::Composition;
use crate::{
    App, ComposeOpening, CompositionId, QuoteSource, ai::ReplyDraftHeld,
    protocol::StagedAttachment, reference::MessageRef,
};

/// A composer about to open, gathered by whichever path found what it opens on.
pub(super) struct Opening {
    /// The account the message goes out from, and whose Drafts folder its saves go to.
    pub(super) account: AccountId,
    /// The header every save of the composition carries.
    pub(super) message_id: MessageIdHeader,
    /// What the server stores it under now, when it is already stored.
    pub(super) key: Option<ProviderKey>,
    pub(super) kind: ComposeKind,
    /// The conversation it belongs to.
    pub(super) threading: Option<Threading>,
    /// The parts the pictures in its quoted original came from, `cid:`-addressed from its HTML.
    pub(super) pictures: Vec<InlinePart>,
    /// The `To`, `Cc` and `Bcc` fields, each comma-joined.
    pub(super) to: String,
    pub(super) cc: String,
    pub(super) bcc: String,
    pub(super) subject: String,
    /// A stored message's `text/html`, unsanitised; `None` when it has none or is not stored.
    pub(super) html: Option<String>,
    pub(super) text: String,
    pub(super) quote: Option<QuoteSource>,
    /// Its files, already staged where the host's composer reads them.
    pub(super) attachments: Vec<StagedAttachment>,
    pub(super) attachments_failed: bool,
    pub(super) seeds_signature: bool,
    /// The importance it goes out with until the user picks another: a stored message's own, and
    /// normal for anything new.
    pub(super) importance: Importance,
    /// The message a reply answers, when the composer is opened on it.
    pub(super) answering: Option<MessageRef>,
    /// Whether it is a drafted reply already (`docs/ai.md` rule 25): a stored draft or a queued
    /// send carrying the mark.
    pub(super) drafted: bool,
}

impl<P: Provider> App<P> {
    /// Joins `composition` to the message and answers with what its composer opens from.
    ///
    /// Opening into an id that is already open replaces what was known about it, which is what
    /// a host reusing an id means by it.
    pub(super) fn open_composition(
        &self,
        composition: &CompositionId,
        opening: Opening,
    ) -> ComposeOpening {
        let Opening {
            account,
            message_id,
            key,
            kind,
            threading,
            pictures,
            to,
            cc,
            bcc,
            subject,
            html,
            text,
            quote,
            attachments,
            attachments_failed,
            seeds_signature,
            importance,
            answering,
            drafted,
        } = opening;
        let body_html = html
            .filter(|html| !html.trim().is_empty())
            .map_or_default(|html| engine_html::sanitize_for_composer(&html, &pictures));
        let reply_draft =
            ReplyDraftHeld::opening(body_html.is_empty() && text.trim().is_empty(), drafted);
        let mut state = self.drafts.lock().expect("drafts mutex poisoned");
        // A composer that has just opened has saved nothing, whatever a composition of this
        // name did before it: the hint is per composer, and one reading "Saved" on a draft
        // this composer has not touched is the state of the one before it
        // (`docs/reading-window.md`).
        state.status.remove(composition);
        state.open.insert(
            composition.clone(),
            Composition {
                key,
                threading,
                pictures: Arc::from(pictures),
                kind,
                importance,
                opened_importance: importance,
                answering,
                reply_draft,
                ..Composition::new(account.clone(), message_id)
            },
        );
        ComposeOpening {
            composition: composition.as_str().to_owned(),
            kind,
            opens_in_body: crate::compose_request::opens_in_body(&to),
            account: account.as_str().to_owned(),
            to,
            cc,
            bcc,
            subject,
            body_html,
            body_text: text,
            quote,
            attachments,
            attachments_failed,
            seeds_signature,
            moved: None,
        }
    }

    /// Puts on a draft built for `composition` what its composer could not hold: the conversation
    /// the message belongs to, and the importance it goes out with (normal for a message written
    /// in no composer, such as an assistant's).
    pub(crate) fn with_composition(
        &self,
        composition: Option<&CompositionId>,
        draft: Draft,
    ) -> Draft {
        let (threading, importance) = self
            .joined(composition, |open| {
                (open.threading.clone(), open.importance)
            })
            .unwrap_or_default();
        let draft = draft.with_importance(importance);
        match threading {
            Some(Threading {
                in_reply_to: Some(parent),
                references,
            }) => draft.in_reply_to(parent, references),
            Some(Threading {
                in_reply_to: None,
                references,
            }) => draft.with_references(references),
            None => draft,
        }
    }

    /// What `composition`'s composer is doing: a new message for one the core was never told of.
    pub(crate) fn composition_kind(&self, composition: Option<&CompositionId>) -> ComposeKind {
        self.joined(composition, |open| open.kind)
            .unwrap_or(ComposeKind::New)
    }

    /// The parts the pictures in `composition`'s quoted original came from: empty for a
    /// composition that quotes nothing.
    pub(crate) fn composition_pictures(
        &self,
        composition: Option<&CompositionId>,
    ) -> Arc<[InlinePart]> {
        self.joined(composition, |open| Arc::clone(&open.pictures))
            .unwrap_or_else(|| Arc::from([]))
    }

    /// `read` of what the core knows of `composition`, or `None` for a composition it was never
    /// told of: the one lock and lookup every accessor of an open composer goes through.
    pub(super) fn joined<T>(
        &self,
        composition: Option<&CompositionId>,
        read: impl FnOnce(&super::state::Composition) -> T,
    ) -> Option<T> {
        let composition = composition?;
        self.drafts
            .lock()
            .expect("drafts mutex poisoned")
            .open
            .get(composition)
            .map(read)
    }
}
