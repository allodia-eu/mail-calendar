//! The form's reply: what the person changed, over the reply as read. A part not changed is
//! written back exactly as it was read, so a window set elsewhere to the second keeps its
//! instants and a message keeps its HTML, until the person changes that part
//! (`docs/automatic-replies.md` rules 7 to 10).

use engine_api::{
    AccountId, AutoReply, CalendarDate, ReplyAudience, ReplyBodies, TimeZoneId, UtcDateTime,
    VacationPart, VacationResponse, VacationVocabulary, WindowSupport,
};
use mailcal_viewmodel::automatic_replies::{
    ReplyAudienceView, ReplyBody, ReplyBound, ReplyMomentView, ReplyRefusal,
};

use super::{
    AutomaticReplyChange, Read,
    dates::{self, Clock},
};

/// One end of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bound {
    /// As read.
    AsRead,
    /// A day and a time the person set, or no day.
    Set {
        day: Option<CalendarDate>,
        time: Clock,
    },
}

/// A text field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Typed {
    /// As read.
    AsRead,
    /// As the person typed it.
    Text(String),
}

/// The selected account's reply as the form holds it.
#[derive(Debug, Clone)]
pub(super) struct Draft {
    pub(super) account: AccountId,
    /// The reply the form works on, which a Save is guarded by.
    pub(super) base: Box<Read>,
    pub(super) enabled: bool,
    pub(super) start: Bound,
    pub(super) end: Bound,
    pub(super) subject: Typed,
    /// The editor's HTML, sanitised, once the person changed the message.
    pub(super) message: Typed,
    pub(super) audience: ReplyAudience,
    /// Names the message the editor was last given (`ReplyMessageView::seed`).
    pub(super) seed: u64,
}

impl Draft {
    /// The form on `read`, nothing changed, its editor given `seed`.
    pub(super) fn of(account: AccountId, read: &Read, seed: u64) -> Self {
        Self {
            account,
            enabled: read.reply.enabled,
            start: Bound::AsRead,
            end: Bound::AsRead,
            subject: Typed::AsRead,
            message: Typed::AsRead,
            audience: read.reply.audience,
            base: Box::new(read.clone()),
            seed,
        }
    }

    /// The reply Save writes; `None` while a moment cannot be placed in `zone`.
    pub(super) fn reply(&self, zone: &TimeZoneId) -> Option<VacationResponse> {
        let read = &self.base.reply;
        let mut reply = read.clone();
        reply.enabled = self.enabled;
        reply.window.start = instant(self.start, read.window.start, zone).ok()?;
        reply.window.end = instant(self.end, read.window.end, zone).ok()?;
        if let Typed::Text(subject) = &self.subject {
            let subject = one_line_break(subject);
            reply.reply.subject = (!subject.trim().is_empty()).then_some(subject);
        }
        if let Some(html) = self.edited_message() {
            reply.reply.text = (self.base.vocabulary.bodies() == ReplyBodies::TextAndHtml)
                .then(|| engine_api::html_to_text(html));
            reply.reply.html = Some(html.to_owned());
        }
        reply.audience = self.audience;
        Some(reply)
    }

    /// Moves the form onto `read`, keeping what was typed: the switch and the audience follow the
    /// read where they were left as they were. `next_seed` names a message the editor must load,
    /// where the one it follows changed.
    pub(super) fn rebase(&mut self, read: Box<Read>, next_seed: impl FnOnce() -> u64) {
        if self.enabled == self.base.reply.enabled {
            self.enabled = read.reply.enabled;
        }
        if self.audience == self.base.reply.audience {
            self.audience = read.reply.audience;
        }
        let shown = self.body();
        self.base = read;
        if self.body() != shown {
            self.seed = next_seed();
        }
    }

    /// Whether any field was changed since the reply was read, whatever it now comes to.
    pub(super) fn touched(&self) -> bool {
        self.enabled != self.base.reply.enabled
            || self.start != Bound::AsRead
            || self.end != Bound::AsRead
            || self.subject != Typed::AsRead
            || self.edited_message().is_some()
            || self.audience != self.base.reply.audience
    }

    /// Whether Save would write something other than what was read.
    pub(super) fn changed(&self, zone: &TimeZoneId) -> bool {
        let read = &self.base.reply;
        self.reply(zone).is_none_or(|reply| {
            reply.enabled != read.enabled
                || reply.window != read.window
                || reply.reply != read.reply
                || reply.audience != read.audience
        })
    }

    /// Applies `change`; a day or a time that is not one, or an audience the account does not
    /// offer, does nothing. A field brought back to what was read is as read again, so a day or a
    /// time set to the one shown keeps the instant it was read with, and a form that comes to no
    /// change holds none (it follows the next read, and offers no Discard).
    pub(super) fn apply(&mut self, change: AutomaticReplyChange, zone: &TimeZoneId) {
        match change {
            AutomaticReplyChange::SetEnabled { enabled } => self.enabled = enabled,
            AutomaticReplyChange::SetDate { bound, date } => {
                let day = match date.as_deref().map(dates::parse_day) {
                    None => None,
                    Some(None) => return,
                    Some(Some(day)) => Some(day),
                };
                let (shown, time) = self.moment(bound, zone);
                if shown != day || self.bound(bound) != Bound::AsRead {
                    *self.bound_mut(bound) = Bound::Set {
                        day,
                        time: time.unwrap_or_default(),
                    };
                    self.settle_bound(bound, zone);
                }
            }
            AutomaticReplyChange::SetTime { bound, time } => {
                let Some(time) = dates::parse_time(&time) else {
                    return;
                };
                let (day, shown) = self.moment(bound, zone);
                if shown != Some(time) || self.bound(bound) != Bound::AsRead {
                    *self.bound_mut(bound) = Bound::Set { day, time };
                    self.settle_bound(bound, zone);
                }
            }
            AutomaticReplyChange::SetSubject { subject } => {
                let read = self.base.reply.reply.subject.as_deref().unwrap_or_default();
                self.subject = if one_line_break(&subject) == read {
                    Typed::AsRead
                } else {
                    Typed::Text(subject)
                };
            }
            // Sanitised as it comes in: it is the editor's, and it is given back to an editor
            // (`docs/composer-security.md`, Gate 10).
            AutomaticReplyChange::SetMessage { html, seed } => {
                // Sent by an editor that loaded another message (before Discard, another
                // account's, or a re-read with other words): it is not what the form shows.
                if seed != self.seed {
                    log::debug!(
                        "automatic replies: dropped a message from an editor on an older seed"
                    );
                    return;
                }
                let html = engine_api::sanitize_inert_without_media(&html);
                self.message = match read_body(&self.base.reply.reply) {
                    ReplyBody::Html(read) if read == html => Typed::AsRead,
                    _ => Typed::Text(html),
                };
            }
            AutomaticReplyChange::SetAudience { audience } => {
                let audience = audience_of(audience);
                if self.base.vocabulary.audiences().contains(&audience) {
                    self.audience = audience;
                }
            }
        }
    }

    /// Puts one end back to as read where it comes to the instant read: a day cleared where none
    /// was read, a time set with no day, a day moved away and back.
    fn settle_bound(&mut self, bound: ReplyBound, zone: &TimeZoneId) {
        let window = &self.base.reply.window;
        let read = match bound {
            ReplyBound::Start => window.start,
            ReplyBound::End => window.end,
        };
        if instant(self.bound(bound), read, zone).is_ok_and(|at| at == read) {
            *self.bound_mut(bound) = Bound::AsRead;
        }
    }

    fn bound(&self, bound: ReplyBound) -> Bound {
        match bound {
            ReplyBound::Start => self.start,
            ReplyBound::End => self.end,
        }
    }

    fn bound_mut(&mut self, bound: ReplyBound) -> &mut Bound {
        match bound {
            ReplyBound::Start => &mut self.start,
            ReplyBound::End => &mut self.end,
        }
    }

    /// The day and time one end shows; the time is kept with no day where the person set one.
    fn moment(
        &self,
        bound: ReplyBound,
        zone: &TimeZoneId,
    ) -> (Option<CalendarDate>, Option<Clock>) {
        match self.bound(bound) {
            Bound::Set { day, time } => (day, Some(time)),
            Bound::AsRead => {
                let read = &self.base.reply.window;
                let at = match bound {
                    ReplyBound::Start => read.start,
                    ReplyBound::End => read.end,
                };
                at.and_then(|at| dates::shown(at, zone))
                    .map_or((None, None), |(day, time)| (Some(day), Some(time)))
            }
        }
    }

    /// One end as the form shows it: a time only beside a day.
    pub(super) fn moment_view(&self, bound: ReplyBound, zone: &TimeZoneId) -> ReplyMomentView {
        match self.moment(bound, zone) {
            (Some(day), time) => ReplyMomentView {
                date: Some(dates::day_text(day)),
                time: Some(dates::time_text(time.unwrap_or_default())),
            },
            (None, _) => ReplyMomentView {
                date: None,
                time: None,
            },
        }
    }

    /// The HTML Save writes in place of the message as read: what the editor sent, where it is
    /// not the HTML the editor was given for the reply as read.
    pub(super) fn edited_message(&self) -> Option<&str> {
        let Typed::Text(html) = &self.message else {
            return None;
        };
        match read_body(&self.base.reply.reply) {
            ReplyBody::Html(read) if read == *html => None,
            _ => Some(html),
        }
    }

    /// What the editor opens with.
    pub(super) fn body(&self) -> ReplyBody {
        match &self.message {
            Typed::AsRead => read_body(&self.base.reply.reply),
            Typed::Text(html) => ReplyBody::Html(html.clone()),
        }
    }

    /// The subject the form shows.
    pub(super) fn shown_subject(&self) -> String {
        match &self.subject {
            Typed::AsRead => self.base.reply.reply.subject.clone().unwrap_or_default(),
            Typed::Text(text) => text.clone(),
        }
    }
}

/// `body` as text, for a row that shows the message without an editor: the engine's text of its
/// HTML, or its text, without the white space around it.
pub(super) fn preview(body: &ReplyBody) -> String {
    match body {
        ReplyBody::Html(html) => engine_api::html_to_text(html).trim().to_owned(),
        ReplyBody::Text(text) => text.trim().to_owned(),
    }
}

/// What the editor opens with for a reply as read: its HTML, sanitised, else its text. A reply
/// with no words opens as empty HTML: text, even empty, is loaded as a line, and the editor shows
/// its placeholder only while it holds nothing.
fn read_body(reply: &AutoReply) -> ReplyBody {
    match (&reply.html, &reply.text) {
        (Some(html), _) => ReplyBody::Html(engine_api::sanitize_inert_without_media(html)),
        (None, Some(text)) if !text.trim().is_empty() => ReplyBody::Text(text.clone()),
        (None, _) => ReplyBody::Html(String::new()),
    }
}

/// A day and a time that cannot be placed in the display zone.
struct Unplaced;

/// The instant one end writes: as read, none, or the person's day and time in `zone`.
fn instant(
    bound: Bound,
    read: Option<UtcDateTime>,
    zone: &TimeZoneId,
) -> Result<Option<UtcDateTime>, Unplaced> {
    match bound {
        Bound::AsRead => Ok(read),
        Bound::Set { day: None, .. } => Ok(None),
        Bound::Set {
            day: Some(day),
            time,
        } => dates::instant(day, time, zone).map(Some).ok_or(Unplaced),
    }
}

/// `text` with every line break as `\n`: a text field on Windows gives `\r`, and a pasted one may
/// give `\r\n`.
fn one_line_break(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Whether `reply` says something a reader sees: the text of its HTML, else its text, holds more
/// than white space. An editor's empty paragraph is no message.
pub(crate) fn says_something(reply: &AutoReply) -> bool {
    let text = match (&reply.html, &reply.text) {
        (Some(html), _) => engine_api::html_to_text(html),
        (None, Some(text)) => text.clone(),
        (None, None) => String::new(),
    };
    !text.trim().is_empty()
}

/// Why `reply` cannot be written to an account whose reply holds `vocabulary`; `None` when it
/// can. The one answer behind the form's held Save and the write's refusal.
pub(crate) fn refusal(
    vocabulary: &VacationVocabulary,
    reply: &VacationResponse,
) -> Option<ReplyRefusal> {
    if reply.window.is_empty() {
        return Some(ReplyRefusal::EndNotAfterStart);
    }
    let lost = vocabulary.lost_parts(reply);
    if lost.contains(&VacationPart::Window) && vocabulary.window() == WindowSupport::BothEnds {
        return Some(ReplyRefusal::NeedsBothEnds);
    }
    if !lost.is_empty() {
        return Some(ReplyRefusal::NotHeld);
    }
    // Every transport keeps a reply with a body, on or off: a Sieve server refuses one without.
    (!says_something(&reply.reply)).then_some(ReplyRefusal::NoMessage)
}

/// The engine's audience for `view`.
pub(super) fn audience_of(view: ReplyAudienceView) -> ReplyAudience {
    match view {
        ReplyAudienceView::Everyone => ReplyAudience::Everyone,
        ReplyAudienceView::Contacts => ReplyAudience::Contacts,
        ReplyAudienceView::Organization => ReplyAudience::Organization,
        ReplyAudienceView::OrganizationAndContacts => ReplyAudience::OrganizationAndContacts,
        ReplyAudienceView::ContactsInOrganization => ReplyAudience::ContactsInOrganization,
    }
}

/// `audience` as the form shows it.
pub(super) fn audience_view(audience: ReplyAudience) -> ReplyAudienceView {
    match audience {
        ReplyAudience::Contacts => ReplyAudienceView::Contacts,
        ReplyAudience::Organization => ReplyAudienceView::Organization,
        ReplyAudience::OrganizationAndContacts => ReplyAudienceView::OrganizationAndContacts,
        ReplyAudience::ContactsInOrganization => ReplyAudienceView::ContactsInOrganization,
        _ => ReplyAudienceView::Everyone,
    }
}
