//! What a remembered refresh failure *is*, and how long it silences the account.
//!
//! Split out of `token_source.rs` to keep that file under the 500-line cap, and because it is one
//! idea: a refresh can fail in three ways with three different consequences, and every one of
//! them is a decision about when the same refresh token is presented again. How long a refused one
//! waits is the host's answer ([`RefusedGrant`]), which counts the refusals across launches; the
//! two cool-downs for a refresh that brought no answer are here.

use mailcal_oauth::TokenRequestReach;
use time::{Duration, OffsetDateTime};

use super::RefusedGrant;
use crate::AccountError;

/// How long a refresh failure that **provably never left the device** suppresses further
/// attempts for this account.
///
/// Short on purpose. Re-presenting the refresh token after such a failure is not a replay,
/// so the only job here is to collapse the fan-out: every folder provider on the account
/// finds the token stale within the same few milliseconds, and without a shared outcome each
/// one posts its own request. Ten seconds is far longer than that burst and short enough
/// that a user who has just walked back into Wi-Fi does not watch a stale mailbox.
pub(super) const NOT_SENT_COOLDOWN: Duration = Duration::seconds(10);

/// How long a refresh failure that **may already have been processed** suppresses further
/// attempts for this account.
///
/// Longer, and for a different reason. Each attempt against a failing network is an
/// independent chance that *this* is the request the server processes and answers into a
/// void; spending the refresh token and losing its replacement. Retrying in a tight loop
/// does not improve the odds of success, it multiplies the number of rolls. So back off far
/// enough that a bad minute costs one attempt instead of hundreds.
///
/// A server may still accept the refresh token whose answer was lost, for as long as it takes a
/// rotated one back into use. Once this pause has outlasted that, the refresh after it is refused,
/// which is one refusal like any other: it is counted, and by itself asks nobody to sign in.
///
/// It is deliberately shorter than [`super::REFRESH_SKEW`], so a transient blip still gets a second
/// and third try before the cached access token actually dies and the account goes
/// unreachable. A timer is a proxy for the question we actually want to ask; *is the network
/// usable yet*, and the answer arrives with the `blocked`-status work; this is the seam it
/// replaces.
pub(super) const MAYBE_PROCESSED_COOLDOWN: Duration = Duration::seconds(60);

/// Why a refresh failed, in the distinction that decides how long the account holds off **and
/// which error every caller queued behind it is handed**.
///
/// The second half is why this is not just [`TokenRequestReach`]. A refusal the person is asked
/// about surfaces as [`AccountError::SigninRejected`] however it is served, from the server or from
/// this memo, because that variant is what raises the "sign in again" prompt (rule 12); one they
/// are not asked about never does, so an account that waits looks the same to every caller.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FailureKind {
    /// The server answered, refusing the stored refresh token (`invalid_grant`), and this is what
    /// the host made of it.
    Refused(RefusedGrant),
    /// No usable answer arrived, classified by how far the request provably got.
    Unanswered(TokenRequestReach),
}

impl FailureKind {
    /// How long this failure suppresses further attempts; see the two cool-down constants.
    pub(super) const fn cooldown(self) -> Duration {
        match self {
            Self::Refused(refused) => refused.next_try,
            Self::Unanswered(TokenRequestReach::NotSent) => NOT_SENT_COOLDOWN,
            Self::Unanswered(TokenRequestReach::MaybeProcessed) => MAYBE_PROCESSED_COOLDOWN,
        }
    }

    /// How this failure reads in the line a caller emits when it takes the memo instead of
    /// posting its own request.
    pub(super) const fn describe(self) -> &'static str {
        match self {
            Self::Refused(_) => "with the sign-in refused",
            Self::Unanswered(TokenRequestReach::NotSent) => "before leaving this device",
            Self::Unanswered(TokenRequestReach::MaybeProcessed) => {
                "after possibly reaching the server"
            }
        }
    }

    /// The error to hand a caller that took this memo, preserving the one distinction downstream
    /// acts on: a sign-in the person is asked about, or a failure the next try may not meet.
    pub(super) fn error(self, message: &str) -> AccountError {
        match self {
            Self::Refused(RefusedGrant { ask: true, .. }) => {
                AccountError::SigninRejected(message.to_owned())
            }
            Self::Refused(_) | Self::Unanswered(_) => {
                AccountError::Graph(format!("token refresh: {message}"))
            }
        }
    }
}

/// A remembered refresh failure: when it happened, why, and what to tell the callers that arrive
/// while it still stands. One timed later than now is over: the clock was put back since.
pub(super) struct RefreshFailure {
    pub(super) at: OffsetDateTime,
    pub(super) kind: FailureKind,
    pub(super) message: String,
}
