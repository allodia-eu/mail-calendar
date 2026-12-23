//! What a grant carries, and what a refusal of one means.
//!
//! Split from `lib.rs` because it is a vocabulary rather than a flow: every provider's token
//! source reads it, and none of them cares how a request is posted.

use crate::OAuthError;

/// What a token endpoint's refusal means for the stored grant, and therefore what the remedy is.
///
/// The three arms differ in the only way a caller cares about: whether waiting helps, whether
/// signing in again helps, and whether the person is still signed in meanwhile. Classified here,
/// once, so no caller matches on error text: the rule the mail side already follows through
/// `FailureClass::Authentication`, applied to the OAuth layer every provider shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantRefusal {
    /// The grant is **dead**: expired, revoked here, or withdrawn at the provider
    /// (`invalid_grant`), or worth nothing until the person signs in or consents again
    /// (`interaction_required`, `consent_required`, `login_required`, which Microsoft answers a
    /// refresh with), and the server did not call that temporary. A host asks for a new sign-in
    /// only once it has heard this more than once: a server can say it and accept the same token
    /// later.
    Dead,
    /// The grant is **alive but under-scoped**: it was issued without a scope this build asked
    /// for (`invalid_scope`). The person is still signed in and most of the app still works;
    /// re-consenting is what widens it, and waiting never will.
    ///
    /// [`crate::refresh`] names no scope, so a refresh should never be answered with this. A mail
    /// account's token source therefore treats it as it treats [`Indeterminate`](Self::Indeterminate):
    /// a refresh that did not work, which says nothing about the grant.
    Underscoped,
    /// Anything else: a refusal the server calls temporary ([`OAuthError::is_temporary`]), a
    /// configuration fault, an unreachable endpoint, a body that could not be read. Nobody learned
    /// anything about the grant, so nothing about it may change.
    Indeterminate,
}

/// The errors a refresh is answered with once only the person can bring a token: RFC 6749 §5.2's
/// refused grant, and the OpenID Connect Core §3.1.2.6 ones.
const NEEDS_THE_PERSON: [&str; 4] = [
    "invalid_grant",
    "interaction_required",
    "consent_required",
    "login_required",
];

impl OAuthError {
    /// What this refusal means for the stored grant. See [`GrantRefusal`].
    #[must_use]
    pub fn refusal(&self) -> GrantRefusal {
        match self {
            Self::Endpoint {
                temporary: true, ..
            } => GrantRefusal::Indeterminate,
            Self::Endpoint { error, .. } if NEEDS_THE_PERSON.contains(&error.as_str()) => {
                GrantRefusal::Dead
            }
            Self::Endpoint { error, .. } if error == "invalid_scope" => GrantRefusal::Underscoped,
            _ => GrantRefusal::Indeterminate,
        }
    }

    /// Whether this is a definite refusal of the grant ([`GrantRefusal::Dead`]), rather than a
    /// fault that says nothing about it.
    #[must_use]
    pub fn refuses_the_grant(&self) -> bool {
        self.refusal() == GrantRefusal::Dead
    }

    /// Whether the endpoint answered that it does not take the request for now: it said so
    /// itself, or it answered `429` or `5xx`. The same request can be made again later.
    #[must_use]
    pub fn is_temporary(&self) -> bool {
        matches!(
            self,
            Self::Endpoint {
                temporary: true,
                ..
            }
        )
    }
}

/// The scopes a grant actually carries, and what this build wanted.
///
/// A token response names the granted scope only when it **differs** from what was requested
/// (RFC 6749 §5.1), so an empty one means "you got what you asked for" and not "you got
/// nothing": the difference between a working account and one this type would report as broken.
/// Constructing it through [`GrantedScopes::from_response`] is what keeps that distinction in one
/// place instead of at every call site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantedScopes(Vec<String>);

impl GrantedScopes {
    /// What the grant carries, from a token response's `scope` and the scopes that were asked
    /// for.
    ///
    /// `response_scope` empty ⇒ the request was granted as asked, so `requested` is the answer.
    #[must_use]
    pub fn from_response(response_scope: &str, requested: &[String]) -> Self {
        if response_scope.trim().is_empty() {
            return Self(requested.to_vec());
        }
        Self(
            response_scope
                .split_whitespace()
                .map(ToOwned::to_owned)
                .collect(),
        )
    }

    /// What a **refresh** response says the grant now carries, or `None` when it names nothing.
    ///
    /// A refresh sends no scope (`refresh`), which RFC 6749 §6 reads as the original grant, so a
    /// response that names none says "unchanged" and the stored set stands. Falling back to the
    /// requested set here, as [`from_response`](Self::from_response) does for an authorisation,
    /// would record this build's list over a grant issued before that list grew.
    #[must_use]
    pub fn from_refresh(response_scope: &str) -> Option<Self> {
        (!response_scope.trim().is_empty()).then(|| Self::from_response(response_scope, &[]))
    }

    /// Whether `other` carries the same scopes, in whatever order each server wrote them.
    #[must_use]
    pub fn same_as(&self, other: &[String]) -> bool {
        let mut mine: Vec<&String> = self.0.iter().collect();
        let mut theirs: Vec<&String> = other.iter().collect();
        mine.sort_unstable();
        mine.dedup();
        theirs.sort_unstable();
        theirs.dedup();
        mine == theirs
    }

    /// What was recorded for a grant a previous launch stored.
    #[must_use]
    pub fn from_stored(scopes: Vec<String>) -> Self {
        Self(scopes)
    }

    /// Whether the grant carries `scope`.
    #[must_use]
    pub fn grants(&self, scope: &str) -> bool {
        self.0.iter().any(|held| held == scope)
    }

    /// The ones in `wanted` this grant does not carry, in the order given.
    ///
    /// Empty means every wanted scope is held, which is the only shape a caller should treat as
    /// "nothing to ask for". A feature names the scope it needs and asks here, so adding a scope
    /// is one line at the feature rather than a new branch in a client.
    #[must_use]
    pub fn missing<'a>(&self, wanted: &[&'a str]) -> Vec<&'a str> {
        wanted
            .iter()
            .copied()
            .filter(|scope| !self.grants(scope))
            .collect()
    }

    /// The scopes themselves, for storing beside the grant.
    #[must_use]
    pub fn as_slice(&self) -> &[String] {
        &self.0
    }
}

#[cfg(test)]
#[path = "grant_tests.rs"]
mod tests;
