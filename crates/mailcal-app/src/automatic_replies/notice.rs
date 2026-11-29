//! The standing notice that an account's automatic reply is being sent
//! (`docs/automatic-replies.md` rules 14 to 16, `docs/notices.md`): which accounts' replies are
//! sending now, which the person dismissed, and the timer that decides again at the next moment
//! a reply starts or stops being sent, so nothing polls.

use engine_api::{AccountId, AutoReply, Provider, UtcDateTime, VacationResponse};
use mailcal_viewmodel::automatic_replies::ReplySending;

use super::{RepliesState, Timer, dates};
use crate::{App, Surface};

/// Names a reply as it stands, by when it runs, what it says and whom it answers: an FNV-1a hash,
/// so the same reply has the same fingerprint on every launch and in every build, and the words
/// never reach the preferences file.
pub(super) fn fingerprint(reply: &VacationResponse) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |part: Option<&str>| {
        // A part absent and a part empty are told apart, and no part runs into the next.
        let bytes = part.map_or(&[0xff][..], str::as_bytes);
        for byte in bytes.iter().chain(&[0x00]) {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    let at = |at: Option<UtcDateTime>| at.map(UtcDateTime::to_sortable_string);
    feed(at(reply.window.start).as_deref());
    feed(at(reply.window.end).as_deref());
    let audience = format!("{:?}", reply.audience);
    feed(Some(&audience));
    let words = |feed: &mut dyn FnMut(Option<&str>), part: &AutoReply| {
        feed(part.subject.as_deref());
        feed(part.text.as_deref());
        feed(part.html.as_deref());
    };
    words(&mut feed, &reply.reply);
    if let Some(outside) = &reply.outside_reply {
        words(&mut feed, outside);
    }
    drop(feed);
    format!("{hash:016x}")
}

impl RepliesState {
    /// The next moment after `now` a reply that is on starts or stops being sent.
    fn next_edge(&self, now: UtcDateTime) -> Option<UtcDateTime> {
        self.readings
            .values()
            .filter_map(super::Reading::known)
            .filter(|read| read.reply.enabled)
            .flat_map(|read| [read.reply.window.start, read.reply.window.end])
            .flatten()
            .filter(|edge| *edge > now)
            .min()
    }

    /// Forgets the dismissal of `account`'s notice, persisting that.
    pub(super) fn forget_dismissal(&mut self, account: &AccountId) {
        if self.dismissed.remove(account.as_str()).is_some() {
            self.persist_dismissals();
        }
    }

    fn persist_dismissals(&self) {
        let dismissed = self.dismissed.clone();
        self.file.edit(move |prefs| {
            prefs.dismissed_automatic_replies.clone_from(&dismissed);
        });
    }
}

impl<P: Provider> App<P> {
    /// Every account used for mail whose automatic reply, as last read, is being sent now, and
    /// whose notice the person has not dismissed on this reply: the notice's facts, in the account
    /// order. Read from memory.
    #[must_use]
    pub fn automatic_replies_sending(&self) -> Vec<ReplySending> {
        let senders = self.accounts.senders();
        let state = self.replies_state();
        let Some(now) = (state.clock.0)() else {
            return Vec::new();
        };
        senders
            .iter()
            .filter_map(|(account, _)| {
                let read = state.readings.get(account)?.known()?;
                if !read.reply.replies_at(now) {
                    return None;
                }
                let fingerprint = fingerprint(&read.reply);
                if state.dismissed.get(account.as_str()) == Some(&fingerprint) {
                    return None;
                }
                Some(ReplySending {
                    account_id: account.as_str().to_owned(),
                    fingerprint,
                    turning_off: state.writing(account) == Some(super::Change::TurnOff),
                })
            })
            .collect()
    }

    /// Dismisses `account`'s notice on the reply `fingerprint` names, which it stays dismissed on,
    /// across launches, until that reply changes or is seen switched off. Answers whether it was
    /// standing; one already gone or for another reply is left alone.
    pub fn dismiss_automatic_reply(&self, account: &str, fingerprint: &str) -> bool {
        let standing = self
            .automatic_replies_sending()
            .iter()
            .any(|sending| sending.account_id == account && sending.fingerprint == fingerprint);
        if standing {
            let mut state = self.replies_state();
            state
                .dismissed
                .insert(account.to_owned(), fingerprint.to_owned());
            state.persist_dismissals();
            drop(state);
            self.observer.surface_changed(Surface::Notices);
        }
        standing
    }

    /// The timer asked for under `generation` has run out: the notice and the page are decided
    /// again, and the next timer asked for. A timer asked for before the last one does nothing.
    pub fn automatic_replies_timer_fired(&self, generation: u64) {
        if self.replies_state().timer_generation != generation {
            return;
        }
        self.observer.surface_changed(Surface::Notices);
        self.observer.surface_changed(Surface::AutomaticReplies);
        self.schedule_reply_edge();
    }

    /// Asks for a timer to the next moment a reply starts or stops being sent; a timer asked for
    /// before it does nothing when it runs out.
    pub(super) fn schedule_reply_edge(&self) {
        let asked = {
            let mut state = self.replies_state();
            state.timer_generation += 1;
            let generation = state.timer_generation;
            let now = (state.clock.0)();
            let after = now.and_then(|now| dates::until(now, state.next_edge(now)?));
            state
                .timer
                .clone()
                .zip(after)
                .map(|(timer, after)| (timer, after, generation))
        };
        if let Some((Timer(timer), after, generation)) = asked {
            timer(after, generation);
        }
    }

    /// Reads the wall clock through `clock` instead, for tests.
    #[cfg(test)]
    pub(crate) fn set_automatic_replies_clock(
        &self,
        clock: impl Fn() -> Option<UtcDateTime> + Send + Sync + 'static,
    ) {
        self.replies_state().clock = super::Clock(std::sync::Arc::new(clock));
    }
}
