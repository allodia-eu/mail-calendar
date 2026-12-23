//! How often an account's stored sign-in was refused since it last worked, and when that is
//! enough to ask the person to sign in again.
//!
//! One refusal is no proof: a token endpoint can refuse a grant and accept it later, a mail server
//! can do so with an access token, and a sign-in asked for too soon costs the person one they still
//! had. Kept in the preferences, so the refusals of one launch count in the next.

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

    /// These and `other` together.
    fn with(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            count: self.count.saturating_add(other.count),
            first_at: self.first_at.min(other.first_at),
            last_at: self.last_at.max(other.last_at),
        }
    }
}

/// The refusals of one account's stored sign-in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignInRefusals {
    /// Those of the grant, by the token endpoint. A renewal ends them.
    #[serde(flatten)]
    pub grant: Refusals,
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
        self.grant.is_empty() && self.tokens.is_empty()
    }

    /// These and one more of the grant at `now`.
    #[must_use]
    pub const fn and_the_grant(self, now: OffsetDateTime) -> Self {
        Self {
            grant: self.grant.and_another(now),
            ..self
        }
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
            ..self
        }
    }

    /// Whether these are enough to ask the person to sign in again: enough of them, the last long
    /// enough after the first.
    #[must_use]
    pub fn ask(self) -> bool {
        let all = self.grant.with(self.tokens);
        all.count >= Self::NEEDED
            && all.last_at.saturating_sub(all.first_at) >= Self::SPAN.whole_seconds()
    }

    /// How long to leave the token endpoint alone after the last refusal of the grant.
    #[must_use]
    pub const fn next_try(self) -> Duration {
        if self.grant.count <= 1 {
            Duration::minutes(1)
        } else {
            Duration::minutes(10)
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
                refusals.and_the_grant(at(minute))
            })
    }

    fn tokens_refused_at(minutes: &[i64]) -> SignInRefusals {
        minutes
            .iter()
            .fold(SignInRefusals::default(), |refusals, &minute| {
                refusals.and_a_token(at(minute))
            })
    }

    /// What counts is how far apart the refusals were, not how long ago: three within minutes ask
    /// nobody an hour later either.
    #[test]
    fn it_takes_three_refusals_the_last_an_hour_after_the_first() {
        for (minutes, asks) in [
            (&[0][..], false),
            (&[0, 60], false),
            (&[0, 90, 91], true),
            (&[0, 1, 11], false),
            (&[0, 1, 11, 21, 31, 41, 51], false),
            (&[0, 1, 59], false),
            (&[0, 1, 60], true),
        ] {
            assert_eq!(refused_at(minutes).ask(), asks, "{minutes:?}");
        }
    }

    /// A refused access token counts towards the same three, but one token is one refusal however
    /// many requests it is refused for.
    #[test]
    fn refused_tokens_count_ten_minutes_apart_and_with_the_grants() {
        let burst = tokens_refused_at(&[0, 0, 1, 9, 10, 11]);
        assert_eq!(burst.tokens.count, 2);
        assert!(!tokens_refused_at(&[0, 1, 2, 60]).ask(), "two in all");
        assert!(tokens_refused_at(&[0, 10, 60]).ask());

        let both = tokens_refused_at(&[0]).and_the_grant(at(30));
        assert!(!both.ask());
        assert!(both.and_the_grant(at(60)).ask());
        assert_eq!(both.next_try(), Duration::minutes(1), "the grant's first");
    }

    #[test]
    fn the_second_try_comes_after_a_minute_and_the_rest_every_ten() {
        assert_eq!(refused_at(&[0]).next_try(), Duration::minutes(1));
        assert_eq!(refused_at(&[0, 1]).next_try(), Duration::minutes(10));
        assert_eq!(refused_at(&[0, 1, 11]).next_try(), Duration::minutes(10));
    }

    /// The clock was ahead when the first two were counted: the next one starts the hour again
    /// and keeps the count.
    #[test]
    fn a_first_refusal_in_the_future_restarts_its_hour() {
        let third = refused_at(&[600, 601]).and_the_grant(at(0));
        assert_eq!(third.grant.count, 3);
        assert_eq!(third.grant.first_at, at(0).unix_timestamp());
        assert!(!third.ask());
        assert!(third.and_the_grant(at(60)).ask());

        // One token refused in the future holds nothing off either.
        let token = tokens_refused_at(&[600]).and_a_token(at(0));
        assert_eq!(token.tokens.count, 2);
    }

    /// The hour is the wall clock's: one put forward by hand counts as the time it says has
    /// passed, so the question can come early, but never before the third refusal.
    #[test]
    fn a_clock_put_forward_shortens_the_hour_but_not_the_count() {
        assert!(!refused_at(&[0, 24 * 60]).ask());
        assert!(refused_at(&[0, 1, 24 * 60]).ask());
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

        for (id, refusals) in [
            ("a@example.org", refused_at(&[0, 1])),
            ("b@example.org", tokens_refused_at(&[0, 10])),
            ("c@example.org", refused_at(&[0]).and_a_token(at(5))),
        ] {
            prefs.sign_in_refusals.insert(id.to_owned(), refusals);
        }
        save_preferences(&path, &prefs).expect("saved");
        let read: Preferences = load_preferences(&path);
        assert_eq!(read, prefs);
    }

    /// Refusals stored without the time of the last ask nobody by themselves; the next one says
    /// how far apart they are.
    #[test]
    fn refusals_stored_without_their_last_time_load_and_wait_for_the_next() {
        let dir = tempfile::tempdir().expect("a directory");
        let path = dir.path().join("preferences.toml");
        let first_at = at(0).unix_timestamp();
        std::fs::write(
            &path,
            format!("[sign_in_refusals.\"a@example.org\"]\ncount = 3\nfirst_at = {first_at}\n"),
        )
        .expect("written");
        let stored = load_preferences(&path).sign_in_refusals["a@example.org"];
        assert_eq!((stored.grant.count, stored.grant.first_at), (3, first_at));
        assert!(!stored.ask());
        assert!(!stored.and_the_grant(at(59)).ask());
        assert!(stored.and_the_grant(at(60)).ask());
    }
}
