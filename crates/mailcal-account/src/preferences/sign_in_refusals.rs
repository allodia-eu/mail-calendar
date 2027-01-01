//! How often an account's stored sign-in was refused since it last worked, and when that is
//! enough to ask the person to sign in again.
//!
//! One refusal is no proof: a token endpoint can refuse a grant and accept it later, a mail server
//! can do so with an access token, and a sign-in asked for too soon costs the person one they still
//! had.
//!
//! There are two counts, and each is enough by itself: the token endpoint's refusals of the grant,
//! which the sign-in's own record holds ([`crate::SignInCredential::standing`]), and the account's
//! server's refusals of the access tokens that grant brings. Those are kept in the preferences, so
//! the refusals of one launch count in the next.

use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

/// Refusals with nothing accepted between them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Refusals {
    /// How many there were.
    pub count: u32,
    /// When the first was, in seconds since the Unix epoch.
    pub first_at: i64,
    /// When the last was, likewise. Earlier than the first where it was not stored.
    pub last_at: i64,
}

impl Refusals {
    /// Whether there were none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// These and one more at `now`. A first one later than `now` was timed by a clock that has
    /// since been put back, so its hour starts again.
    #[must_use]
    const fn and_another(self, now: OffsetDateTime) -> Self {
        let now = now.unix_timestamp();
        Self {
            count: self.count.saturating_add(1),
            first_at: if self.count == 0 || self.first_at > now {
                now
            } else {
                self.first_at
            },
            last_at: now,
        }
    }

    /// Whether these are enough to ask the person to sign in again: enough of them, the last long
    /// enough after the first.
    #[must_use]
    pub const fn are_enough(&self) -> bool {
        self.count >= SignInRefusals::NEEDED
            && self.last_at.saturating_sub(self.first_at) >= SignInRefusals::SPAN.whole_seconds()
    }
}

/// What an account's own server refused of its stored sign-in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignInRefusals {
    /// Those of an access token the grant had just brought, by the account's own server. One it
    /// accepts ends them; a renewal does not, since each of these tokens is one.
    #[serde(skip_serializing_if = "Refusals::is_empty")]
    pub tokens: Refusals,
}

impl SignInRefusals {
    /// How many refusals it takes before the person is asked.
    pub const NEEDED: u32 = 3;
    /// How long after the first one the last has to be.
    pub const SPAN: Duration = Duration::hours(1);
    /// How long after one refused access token the next one counts: a pass refuses the same token
    /// once per folder, and no other is minted meanwhile.
    pub const TOKENS_APART: Duration = Duration::minutes(10);

    /// Whether there were none.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    /// These and one more of an access token at `now`; the same when the last was less than
    /// [`Self::TOKENS_APART`] ago.
    #[must_use]
    pub const fn and_a_token(self, now: OffsetDateTime) -> Self {
        let since = now.unix_timestamp().saturating_sub(self.tokens.last_at);
        if !self.tokens.is_empty() && since >= 0 && since < Self::TOKENS_APART.whole_seconds() {
            return self;
        }
        Self {
            tokens: self.tokens.and_another(now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Preferences, load_preferences, save_preferences};

    fn at(minutes: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::days(20_000) + Duration::minutes(minutes)
    }

    fn refused_at(minutes: &[i64]) -> SignInRefusals {
        minutes
            .iter()
            .fold(SignInRefusals::default(), |refusals, &minute| {
                refusals.and_a_token(at(minute))
            })
    }

    fn asks(minutes: &[i64]) -> bool {
        refused_at(minutes).tokens.are_enough()
    }

    /// What counts is how far apart the refusals were, not how long ago: three within minutes ask
    /// nobody an hour later either.
    #[test]
    fn it_takes_three_refusals_the_last_an_hour_after_the_first() {
        for (minutes, expected) in [
            (&[0][..], false),
            (&[0, 60], false),
            (&[0, 90, 100], true),
            (&[0, 10, 20], false),
            (&[0, 10, 20, 30, 40, 50], false),
            (&[0, 10, 59], false),
            (&[0, 10, 60], true),
        ] {
            assert_eq!(asks(minutes), expected, "{minutes:?}");
        }
    }

    /// One token is one refusal, however many requests it is refused for.
    #[test]
    fn refused_tokens_count_ten_minutes_apart() {
        let burst = refused_at(&[0, 0, 1, 9, 10, 11]);
        assert_eq!(burst.tokens.count, 2);
        assert!(!asks(&[0, 1, 2, 60]), "two in all");
    }

    /// The clock was ahead when the first two were counted: the next one starts the hour again
    /// and keeps the count.
    #[test]
    fn a_first_refusal_in_the_future_restarts_its_hour() {
        let third = refused_at(&[600, 610, 0]);
        assert_eq!(third.tokens.count, 3);
        assert_eq!(third.tokens.first_at, at(0).unix_timestamp());
        assert!(!third.tokens.are_enough());
        assert!(third.and_a_token(at(60)).tokens.are_enough());
    }

    /// The hour is the wall clock's: one put forward by hand counts as the time it says has
    /// passed, so the question can come early, but never before the third refusal.
    #[test]
    fn a_clock_put_forward_shortens_the_hour_but_not_the_count() {
        assert!(!asks(&[0, 24 * 60]));
        assert!(asks(&[0, 10, 24 * 60]));
    }

    #[test]
    fn stored_preferences_without_refusals_load_with_none_and_keep_what_they_hold() {
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("preferences.toml");
        std::fs::write(&path, "display_timezone = \"Europe/Amsterdam\"\n").expect("written");
        let mut prefs = load_preferences(&path);
        assert_eq!(prefs.display_timezone.as_deref(), Some("Europe/Amsterdam"));
        assert!(prefs.sign_in_refusals.is_empty());

        save_preferences(&path, &prefs).expect("saved");
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(!text.contains("sign_in_refusals"), "{text}");

        prefs
            .sign_in_refusals
            .insert("a@example.org".to_owned(), refused_at(&[0, 10]));
        save_preferences(&path, &prefs).expect("saved");
        let read: Preferences = load_preferences(&path);
        assert_eq!(read, prefs);
    }

    /// A file may count the grant's refusals beside these, which the sign-in's own record does.
    #[test]
    fn refusals_of_the_grant_in_the_file_are_left_out() {
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("preferences.toml");
        let stored = "count = 3\nfirst_at = 1\nlast_at = 9000\n\
                      [sign_in_refusals.\"a@example.org\".tokens]\ncount = 1\nfirst_at = 5\n";
        std::fs::write(
            &path,
            format!("[sign_in_refusals.\"a@example.org\"]\n{stored}"),
        )
        .expect("written");
        let stored = load_preferences(&path).sign_in_refusals["a@example.org"];
        assert_eq!((stored.tokens.count, stored.tokens.first_at), (1, 5));
        assert!(!stored.tokens.are_enough());
    }
}
