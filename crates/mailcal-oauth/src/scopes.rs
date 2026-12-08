//! Which scopes each use of an account asks for, at the two integrated providers.
//!
//! An account is used for some of mail, shared mailboxes, calendar, contacts, colleagues and video
//! meetings, and a sign-in asks for the scopes of those uses only, so a person who wants a calendar
//! is not asked for their mail and an organisation that approved only the mail scopes can still
//! admit the app. The per-scope justification an administrator reads is the table in
//! [`docs/provider-oauth.md`](../../../docs/provider-oauth.md); [`MICROSOFT_GRAPH_SCOPES`] and
//! [`GOOGLE_SCOPES`] carry the reasoning for each scope, and are the union of the groups here.
//!
//! [`MICROSOFT_GRAPH_SCOPES`]: crate::MICROSOFT_GRAPH_SCOPES
//! [`GOOGLE_SCOPES`]: crate::GOOGLE_SCOPES

/// The scopes one use of an account asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScopeGroup {
    /// Everything requested for this use.
    pub requested: &'static [&'static str],
    /// The one scope without which the use cannot open at all. The others serve a feature within
    /// it (sending, a sender name), and a grant without one of them still opens the use and lets
    /// that feature be refused when it is reached.
    pub needed: &'static str,
}

/// One provider's scopes, grouped by use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderScopes {
    /// Requested whatever the account is used for.
    pub always: &'static [&'static str],
    /// Reading and sending mail.
    pub mail: ScopeGroup,
    /// The account's calendar.
    pub calendar: ScopeGroup,
    /// The account's own contacts.
    pub contacts: ScopeGroup,
    /// The organisation's directory, requested only beside contacts.
    pub colleagues: ScopeGroup,
    /// Other mailboxes the person has been given access to, requested only beside mail; `None`
    /// where the provider gives a user's own sign-in no way to open one.
    pub shared_mailboxes: Option<ScopeGroup>,
    /// Other people's calendars the person has been given access to, in a store that is not
    /// theirs, requested only beside calendar; `None` where the provider gives a user's own
    /// sign-in no way to open one.
    pub shared_calendars: Option<ScopeGroup>,
    /// Other people's contacts the person has been given access to, in a store that is not
    /// theirs, requested only beside contacts; `None` where the provider gives a user's own
    /// sign-in no way to open one.
    pub shared_contacts: Option<ScopeGroup>,
    /// Video meetings made through the account; `None` where this app makes none through the
    /// provider.
    pub meetings: Option<ScopeGroup>,
    /// The resource a scope may be granted under without being named, and which a token response
    /// may name it without: Microsoft answers `Mail.ReadWrite` for a request of
    /// `https://graph.microsoft.com/Mail.ReadWrite`, in whatever case it chooses.
    implied_resource: Option<&'static str>,
}

/// Microsoft Graph, delegated.
pub const MICROSOFT: ProviderScopes = ProviderScopes {
    always: &["offline_access", "https://graph.microsoft.com/User.Read"],
    mail: ScopeGroup {
        requested: &[
            "https://graph.microsoft.com/Mail.ReadWrite",
            "https://graph.microsoft.com/Mail.Send",
            "https://graph.microsoft.com/MailboxSettings.ReadWrite",
        ],
        needed: "https://graph.microsoft.com/Mail.ReadWrite",
    },
    calendar: ScopeGroup {
        requested: &["https://graph.microsoft.com/Calendars.ReadWrite"],
        needed: "https://graph.microsoft.com/Calendars.ReadWrite",
    },
    contacts: ScopeGroup {
        requested: &["https://graph.microsoft.com/Contacts.ReadWrite"],
        needed: "https://graph.microsoft.com/Contacts.ReadWrite",
    },
    colleagues: ScopeGroup {
        requested: &["https://graph.microsoft.com/User.ReadBasic.All"],
        needed: "https://graph.microsoft.com/User.ReadBasic.All",
    },
    shared_mailboxes: Some(ScopeGroup {
        requested: &[
            "https://graph.microsoft.com/Mail.ReadWrite.Shared",
            "https://graph.microsoft.com/Mail.Send.Shared",
        ],
        needed: "https://graph.microsoft.com/Mail.ReadWrite.Shared",
    }),
    shared_calendars: Some(ScopeGroup {
        requested: &["https://graph.microsoft.com/Calendars.ReadWrite.Shared"],
        needed: "https://graph.microsoft.com/Calendars.ReadWrite.Shared",
    }),
    shared_contacts: Some(ScopeGroup {
        requested: &["https://graph.microsoft.com/Contacts.ReadWrite.Shared"],
        needed: "https://graph.microsoft.com/Contacts.ReadWrite.Shared",
    }),
    meetings: Some(ScopeGroup {
        requested: &["https://graph.microsoft.com/OnlineMeetings.ReadWrite"],
        needed: "https://graph.microsoft.com/OnlineMeetings.ReadWrite",
    }),
    implied_resource: Some("https://graph.microsoft.com/"),
};

/// Google's APIs. A refresh token comes from request parameters, not a scope; what every account
/// asks for is its own address, so it can be named whichever uses the person allows.
pub const GOOGLE: ProviderScopes = ProviderScopes {
    always: &["https://www.googleapis.com/auth/userinfo.email"],
    mail: ScopeGroup {
        requested: &[
            "https://mail.google.com/",
            "https://www.googleapis.com/auth/gmail.settings.basic",
        ],
        needed: "https://mail.google.com/",
    },
    calendar: ScopeGroup {
        requested: &["https://www.googleapis.com/auth/calendar"],
        needed: "https://www.googleapis.com/auth/calendar",
    },
    contacts: ScopeGroup {
        requested: &[
            "https://www.googleapis.com/auth/contacts",
            "https://www.googleapis.com/auth/contacts.other.readonly",
        ],
        needed: "https://www.googleapis.com/auth/contacts",
    },
    colleagues: ScopeGroup {
        requested: &["https://www.googleapis.com/auth/directory.readonly"],
        needed: "https://www.googleapis.com/auth/directory.readonly",
    },
    // A Gmail account opens another mailbox only through a service account holding
    // domain-wide delegation, never through a user's own grant.
    shared_mailboxes: None,
    // A calendar shared with a Google user arrives in their own calendar list; there is no other
    // person's store for their own grant to open.
    shared_calendars: None,
    // Contacts another Google user shares arrive nowhere a user's own grant reads as a store.
    shared_contacts: None,
    // A Meet space made for an event on a calendar that is not Google's.
    meetings: Some(ScopeGroup {
        requested: &["https://www.googleapis.com/auth/meetings.space.created"],
        needed: "https://www.googleapis.com/auth/meetings.space.created",
    }),
    implied_resource: None,
};

impl ProviderScopes {
    /// Whether `granted`, as a token response spelled it, holds `scope` as this table spells it.
    #[must_use]
    pub fn holds(&self, granted: &[String], scope: &str) -> bool {
        let wanted = self.canonical(scope);
        granted.iter().any(|held| self.canonical(held) == wanted)
    }

    fn canonical(&self, scope: &str) -> String {
        let scope = scope.trim().to_ascii_lowercase();
        match self.implied_resource {
            Some(resource) => scope
                .strip_prefix(resource)
                .map_or_else(|| scope.clone(), ToOwned::to_owned),
            None => scope,
        }
    }
}

#[cfg(test)]
#[path = "scopes_tests.rs"]
mod tests;
