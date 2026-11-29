//! The form's reply: what the person changed, over the reply as read. A part not changed is
//! written back exactly as it was read, so a window set elsewhere to the minute keeps its
//! instants and a reply held with formatting keeps it, until the person changes that part
//! (`docs/automatic-replies.md` rules 7 to 10).

use engine_api::{
    AccountId, AutoReply, CalendarDate, ReplyAudience, TimeZoneId, VacationPart, VacationResponse,
    VacationVocabulary, WindowSupport,
};
use mailcal_viewmodel::automatic_replies::{ReplyAudienceView, ReplyRefusal};

use super::{AutomaticReplyChange, Read, dates};

/// One end of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bound {
    /// As read.
    AsRead,
    /// A day the person set, or none.
    Day(Option<CalendarDate>),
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
    pub(super) first: Bound,
    pub(super) last: Bound,
    pub(super) subject: Typed,
    pub(super) message: Typed,
    pub(super) audience: ReplyAudience,
}

impl Draft {
    /// The form on `read`, nothing changed.
    pub(super) fn of(account: AccountId, read: &Read) -> Self {
        Self {
            account,
            enabled: read.reply.enabled,
            first: Bound::AsRead,
            last: Bound::AsRead,
            subject: Typed::AsRead,
            message: Typed::AsRead,
            audience: read.reply.audience,
            base: Box::new(read.clone()),
        }
    }

    /// The reply Save writes; `None` while a day cannot be placed in `zone`.
    pub(super) fn reply(&self, zone: &TimeZoneId) -> Option<VacationResponse> {
        let read = &self.base.reply;
        let mut reply = read.clone();
        reply.enabled = self.enabled;
        reply.window.start = match self.first {
            Bound::AsRead => read.window.start,
            Bound::Day(None) => None,
            Bound::Day(Some(day)) => Some(dates::start_of(day, zone)?),
        };
        reply.window.end = match self.last {
            Bound::AsRead => read.window.end,
            Bound::Day(None) => None,
            Bound::Day(Some(day)) => Some(dates::end_of(day, zone)?),
        };
        if let Typed::Text(subject) = &self.subject {
            let subject = one_line_break(subject);
            reply.reply.subject = (!subject.trim().is_empty()).then_some(subject);
        }
        if let Some(text) = self.edited_message() {
            reply.reply.text = (!text.is_empty()).then_some(text);
            reply.reply.html = None;
        }
        reply.audience = self.audience;
        Some(reply)
    }

    /// Moves the form onto `read`, keeping what was typed: the switch and the audience follow the
    /// read where they were left as they were.
    pub(super) fn rebase(&mut self, read: Box<Read>) {
        if self.enabled == self.base.reply.enabled {
            self.enabled = read.reply.enabled;
        }
        if self.audience == self.base.reply.audience {
            self.audience = read.reply.audience;
        }
        self.base = read;
    }

    /// Whether any field was changed since the reply was read, whatever it now comes to.
    pub(super) fn touched(&self) -> bool {
        self.enabled != self.base.reply.enabled
            || self.first != Bound::AsRead
            || self.last != Bound::AsRead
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

    /// Applies `change`; a day that is not one, or an audience the account does not offer, does
    /// nothing, and a day set to the one shown keeps the instant it was read with.
    pub(super) fn apply(&mut self, change: AutomaticReplyChange, zone: &TimeZoneId) {
        let read = &self.base.reply;
        match change {
            AutomaticReplyChange::SetEnabled { enabled } => self.enabled = enabled,
            AutomaticReplyChange::SetFirstDay { date } => {
                let shown = read.window.start.and_then(|at| dates::start_day(at, zone));
                set_day(&mut self.first, date, shown.as_deref());
            }
            AutomaticReplyChange::SetLastDay { date } => {
                let shown = read.window.end.and_then(|at| dates::end_day(at, zone));
                set_day(&mut self.last, date, shown.as_deref());
            }
            AutomaticReplyChange::SetSubject { subject } => {
                self.subject = Typed::Text(subject);
            }
            // Kept as the field sent it, so the field sees its own text back. Whether it changes
            // the reply is decided from the text as it stands (`edited_message`), so a paste that
            // empties the field on its way back to the same text changes nothing.
            AutomaticReplyChange::SetMessage { text } => self.message = Typed::Text(text),
            AutomaticReplyChange::SetAudience { audience } => {
                let audience = audience_of(audience);
                if self.base.vocabulary.audiences().contains(&audience) {
                    self.audience = audience;
                }
            }
        }
    }

    /// The text Save writes in place of the reply as read: the text as it stands, with one kind of
    /// line break, where it differs from the text shown for the reply as read; `None` where it
    /// does not, so a reply held as HTML keeps it.
    pub(super) fn edited_message(&self) -> Option<String> {
        let Typed::Text(text) = &self.message else {
            return None;
        };
        let text = one_line_break(text);
        (text != one_line_break(&shown_text(&self.base.reply.reply))).then_some(text)
    }

    /// The text the form shows.
    pub(super) fn shown_message(&self) -> String {
        match &self.message {
            Typed::AsRead => shown_text(&self.base.reply.reply),
            Typed::Text(text) => text.clone(),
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

/// `text` with every line break as `\n`: a text field on Windows gives `\r`, and a pasted one may
/// give `\r\n`.
fn one_line_break(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Sets `bound` to the day `date` names, unless it names the day already shown for it.
fn set_day(bound: &mut Bound, date: Option<String>, shown: Option<&str>) {
    if *bound == Bound::AsRead && date.as_deref() == shown {
        return;
    }
    match date {
        None => *bound = Bound::Day(None),
        Some(text) => {
            if let Some(day) = dates::parse_day(&text) {
                *bound = Bound::Day(Some(day));
            }
        }
    }
}

/// What a reply says, as the form shows it: its text, else its formatted body as text.
pub(super) fn shown_text(reply: &AutoReply) -> String {
    match (&reply.text, &reply.html) {
        (Some(text), _) => text.clone(),
        (None, Some(html)) => engine_api::html_to_text(html),
        (None, None) => String::new(),
    }
}

/// Why `reply` cannot be written to an account whose reply holds `vocabulary`; `None` when it
/// can. The one answer behind the form's held Save and the write's refusal.
pub(crate) fn refusal(
    vocabulary: &VacationVocabulary,
    reply: &VacationResponse,
) -> Option<ReplyRefusal> {
    if reply.window.is_empty() {
        return Some(ReplyRefusal::EndsBeforeStart);
    }
    let lost = vocabulary.lost_parts(reply);
    if lost.contains(&VacationPart::Window) && vocabulary.window() == WindowSupport::BothEnds {
        return Some(ReplyRefusal::NeedsBothDays);
    }
    if !lost.is_empty() {
        return Some(ReplyRefusal::NotHeld);
    }
    // Every transport keeps a reply with a body, on or off: a Sieve server refuses one without.
    let says_nothing = reply.reply.html.is_none()
        && reply
            .reply
            .text
            .as_deref()
            .is_none_or(|text| text.trim().is_empty());
    says_nothing.then_some(ReplyRefusal::NoMessage)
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
