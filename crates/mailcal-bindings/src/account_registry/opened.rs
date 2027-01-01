//! An account as one core uses it: the part that is stored, and beside it what this core opened
//! with it.

use std::sync::Arc;

#[cfg(test)]
use mailcal_account::AccountConfig;
use mailcal_account::{
    AccountShape, GoogleConfig, GraphTokenSource, ImapConnections, JmapAccountConfig,
    MicrosoftConfig, SignInCredential, SignInNumber,
};
use time::OffsetDateTime;

use crate::ConnectedAccount;

/// Which sign-in an account has, shared by every core of the process that uses the account.
#[derive(Debug, Clone)]
pub(crate) enum SignIn {
    /// A password or a pasted secret, which nothing renews.
    Secret(SignInNumber),
    /// A grant, with the tokens it was last given.
    Grant(SignInCredential),
}

impl SignIn {
    pub(crate) fn number(&self) -> SignInNumber {
        match self {
            Self::Secret(number) => *number,
            Self::Grant(credential) => credential.number(),
        }
    }
}

/// What one core opened for an account, which no other core uses: its token source reports to this
/// core's sink, and its connections run on this core's runtime.
#[derive(Debug, Clone)]
pub(crate) struct Live {
    pub(super) sign_in: SignIn,
    /// What every adapter of an account with a grant mints access tokens from.
    pub(super) tokens: Option<Arc<GraphTokenSource>>,
    /// An IMAP account's connections, shared by every folder provider and push watch, so the
    /// account's socket count is the engine's budget however many folders are bound.
    pub(super) connections: Option<Arc<ImapConnections>>,
}

impl Live {
    pub(crate) fn new(
        sign_in: Option<SignIn>,
        tokens: Option<Arc<GraphTokenSource>>,
        connections: Option<Arc<ImapConnections>>,
    ) -> Self {
        let sign_in = match (&tokens, sign_in) {
            (Some(tokens), _) => SignIn::Grant(tokens.sign_in_credential()),
            (None, Some(sign_in)) => sign_in,
            (None, None) => SignIn::Secret(SignInNumber::next()),
        };
        Self {
            sign_in,
            tokens,
            connections,
        }
    }

    /// What the account's adapters mint access tokens from, to be used without a lock held.
    pub(super) fn source(&self) -> Option<Arc<GraphTokenSource>> {
        self.tokens.clone()
    }

    /// What the account's adapters mint access tokens from.
    #[cfg(test)]
    pub(crate) fn tokens(&self) -> Option<&Arc<GraphTokenSource>> {
        self.tokens.as_ref()
    }

    /// Starts the account on an access token its sign-in just minted, as adding an account does.
    pub(crate) fn seed_access_token(&self, access_token: String, expires_at: OffsetDateTime) {
        if let Some(tokens) = &self.tokens {
            tokens.seed_access_token(access_token, expires_at);
        }
    }

    /// Whether this opens an account whose sign-in is `now`: once another core signed the account
    /// in again, what this one holds is the sign-in before.
    pub(super) fn opens(&self, now: &SignIn) -> bool {
        self.sign_in.number() == now.number()
    }
}

/// An account ready to be registered.
pub(crate) struct OpenedAccount {
    pub(crate) stored: ConnectedAccount,
    pub(crate) live: Live,
    /// The settings `stored` was made from, when it changes any of them on purpose: a use it no
    /// longer has, or a link it gains. `None` when it changes none, and then those the account
    /// has are kept.
    pub(crate) since: Option<AccountShape>,
}

impl OpenedAccount {
    pub(crate) const fn new(stored: ConnectedAccount, live: Live) -> Self {
        Self {
            stored,
            live,
            since: None,
        }
    }

    /// An IMAP account, with connections of its own: nothing is connected until the first dial or
    /// watch.
    #[cfg(test)]
    pub(crate) fn imap(config: AccountConfig, tokens: Option<Arc<GraphTokenSource>>) -> Self {
        Self::new(
            ConnectedAccount::imap_account(config),
            Live::new(None, tokens, Some(ImapConnections::new())),
        )
    }

    pub(crate) fn microsoft(config: MicrosoftConfig, tokens: Arc<GraphTokenSource>) -> Self {
        Self::new(
            ConnectedAccount::Microsoft { config },
            Live::new(None, Some(tokens), None),
        )
    }

    pub(crate) fn google(config: GoogleConfig, tokens: Arc<GraphTokenSource>) -> Self {
        Self::new(
            ConnectedAccount::Google { config },
            Live::new(None, Some(tokens), None),
        )
    }

    pub(crate) fn jmap(config: JmapAccountConfig, tokens: Option<Arc<GraphTokenSource>>) -> Self {
        Self::new(
            ConnectedAccount::jmap_account(config),
            Live::new(None, tokens, None),
        )
    }

    /// The same, made from an account whose settings were `since`.
    pub(crate) fn changing(mut self, since: Option<AccountShape>) -> Self {
        self.since = since;
        self
    }
}
