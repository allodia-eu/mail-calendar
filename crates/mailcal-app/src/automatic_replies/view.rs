//! Settings → Automatic replies as the page draws it, read from memory, so a UI thread may ask
//! (`docs/waiting.md` rule 4).

use engine_api::{AccountId, Provider, TimeZoneId, WindowSupport};
use mailcal_viewmodel::automatic_replies::{
    AutomaticRepliesView, ReplyAccountRow, ReplyDates, ReplyDayView, ReplyFormView,
    ReplyFormatting, ReplyListState, ReplyOffer, ReplyWork,
};

use super::{
    Reading, RepliesState, dates,
    draft::{self, Bound, Draft},
};
use crate::App;

impl<P: Provider> App<P> {
    /// Settings → Automatic replies: every account used for mail with whether it offers an
    /// automatic reply, the selected account's reply as the form holds it, and what the last
    /// change came to. Read from memory; pulled after [`crate::Surface::AutomaticReplies`] and
    /// [`crate::Surface::Settings`].
    #[must_use]
    pub fn automatic_replies_page(&self) -> AutomaticRepliesView {
        let senders = self.accounts.senders();
        let zone = self.active_zone();
        let state = self.replies_state();
        let selected = state
            .selected
            .clone()
            .filter(|id| senders.iter().any(|(sender, _)| sender == id))
            .or_else(|| senders.first().map(|(id, _)| id.clone()));
        let reading = selected.as_ref().and_then(|id| state.readings.get(id));
        let form = state
            .draft
            .as_ref()
            .filter(|draft| Some(&draft.account) == selected.as_ref())
            .filter(|_| matches!(reading, Some(Reading::Read(_))))
            .map(|draft| form(&state, draft, &zone));
        AutomaticRepliesView {
            accounts: senders
                .iter()
                .map(|(id, email)| ReplyAccountRow {
                    account_id: id.as_str().to_owned(),
                    email: email.clone(),
                    offer: state
                        .readings
                        .get(id)
                        .map_or(ReplyOffer::NotKnownYet, Reading::offer),
                })
                .collect(),
            selected: selected.as_ref().map(|id| id.as_str().to_owned()),
            state: match reading {
                _ if senders.is_empty() => ReplyListState::NoAccounts,
                None | Some(Reading::NotKnownYet) => ReplyListState::Loading,
                Some(Reading::NotConnected) => ReplyListState::NotConnected,
                Some(Reading::NotOffered) => ReplyListState::NotOffered,
                Some(Reading::Failed { failure, .. }) => ReplyListState::Failed(*failure),
                Some(Reading::Read(_)) => ReplyListState::Read,
            },
            form,
            work: match state.writing_shown() {
                Some(change) => Some(ReplyWork::Writing(change.kind())),
                None => state.reading_shown().then_some(ReplyWork::Reading),
            },
            fields_held: state.fields_held(),
            held: state.held(),
            picker_held: state.picker_held(&zone),
            // Said on its own account's page, or on any once that account is gone.
            outcome: state.outcome.clone().filter(|outcome| {
                Some(outcome.account_id.as_str()) == selected.as_ref().map(AccountId::as_str)
                    || !senders
                        .iter()
                        .any(|(id, _)| id.as_str() == outcome.account_id)
            }),
        }
    }
}

/// The form for `draft`, as [`App::automatic_replies_page`] answers it.
fn form(state: &RepliesState, draft: &Draft, zone: &TimeZoneId) -> ReplyFormView {
    let read = &draft.base.reply;
    let vocabulary = &draft.base.vocabulary;
    let reply = draft.reply(zone);
    let refusal = reply
        .as_ref()
        .and_then(|reply| draft::refusal(vocabulary, reply));
    let changed = draft.changed(zone);
    let day = |bound: Bound, read: Option<engine_api::UtcDateTime>, start: bool| match bound {
        Bound::AsRead => {
            let (date, time) = read.map_or((None, None), |at| {
                if start {
                    dates::start_shown(at, zone)
                } else {
                    dates::end_shown(at, zone)
                }
            });
            ReplyDayView { date, time }
        }
        Bound::Day(day) => ReplyDayView {
            date: day.map(dates::day_text),
            time: None,
        },
    };
    let mut audiences: Vec<_> = vocabulary
        .audiences()
        .iter()
        .copied()
        .map(draft::audience_view)
        .collect();
    let audience = draft::audience_view(draft.audience);
    if !audiences.contains(&audience) {
        audiences.push(audience);
    }
    let now = (state.clock.0)();
    ReplyFormView {
        enabled: draft.enabled,
        // As the notice says it: by the latest read, which a form holding a change may be behind.
        sending_now: now.is_some_and(|now| {
            state
                .readings
                .get(&draft.account)
                .and_then(Reading::known)
                .is_some_and(|latest| latest.reply.replies_at(now))
        }),
        dates: match vocabulary.window() {
            WindowSupport::EitherEnd => Some(ReplyDates::EitherDay),
            WindowSupport::BothEnds => Some(ReplyDates::BothDays),
            _ => None,
        },
        first_day: day(draft.first, read.window.start, true),
        last_day: day(draft.last, read.window.end, false),
        // A subject read from elsewhere is shown even where the account cannot keep one, so it is
        // never written over unseen.
        subject: (vocabulary.has_subject() || read.reply.subject.is_some())
            .then(|| draft.shown_subject()),
        message: draft.shown_message(),
        formatting: read
            .reply
            .html
            .is_some()
            .then_some(if draft.edited_message().is_some() {
                ReplyFormatting::PlainText
            } else {
                ReplyFormatting::KeptUntilEdited
            }),
        audience,
        audiences,
        changed,
        refusal,
        can_save: changed && refusal.is_none() && reply.is_some() && !state.held(),
    }
}
