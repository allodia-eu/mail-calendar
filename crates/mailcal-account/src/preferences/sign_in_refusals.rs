//! How often an account's stored sign-in was refused since it last worked, and when that is
//! enough to ask the person to sign in again.
//!
//! One refusal is no proof: a token endpoint can refuse a grant and accept it later, and a sign-in
//! asked for too soon costs the person one they still had. Kept in the preferences, so the
//! refusals of one launch count in the next.

use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

/// The refusals of one account's stored sign-in, none of them followed by a renewal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignInRefusals {
    /// How many there were.
    pub count: u32,
    /// When the first was, in seconds since the Unix epoch.
    pub first_at: i64,
}

impl SignInRefusals {
    /// How many refusals it takes before the person is asked.
    pub const NEEDED: u32 = 3;
    /// How long after the first one the last has to be.
    pub const SPAN: Duration = Duration::hours(1);

    /// These refusals and one more at `now`. A first refusal later than `now` was timed by a
    /// clock that has since been put back, so its hour starts again.
    #[must_use]
    pub const fn and_another(self, now: OffsetDateTime) -> Self {
        let now = now.unix_timestamp();
        Self {
            count: self.count.saturating_add(1),
            first_at: if self.count == 0 || self.first_at > now {
                now
            } else {
                self.first_at
            },
        }
    }

    /// Whether the last of these, at `now`, is enough to ask the person to sign in again.
    #[must_use]
    pub const fn ask(self, now: OffsetDateTime) -> bool {
        self.count >= Self::NEEDED
            && now.unix_timestamp().saturating_sub(self.first_at) >= Self::SPAN.whole_seconds()
    }

    /// How long to leave the token endpoint alone after the last of these.
    #[must_use]
    pub const fn next_try(self) -> Duration {
        if self.count <= 1 {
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
                refusals.and_another(at(minute))
            })
    }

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
            let last = at(*minutes.last().expect("one refusal at least"));
            assert_eq!(refused_at(minutes).ask(last), asks, "{minutes:?}");
        }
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
        let ahead = refused_at(&[600, 601]);
        assert!(!ahead.ask(at(0)));
        let third = ahead.and_another(at(0));
        assert_eq!((third.count, third.first_at), (3, at(0).unix_timestamp()));
        assert!(!third.ask(at(0)));
        assert!(third.and_another(at(60)).ask(at(60)));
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
            .insert("a@example.org".to_owned(), refused_at(&[0, 1]));
        save_preferences(&path, &prefs).expect("saved");
        let read: Preferences = load_preferences(&path);
        assert_eq!(read, prefs);
    }
}
