//! What the binding layer remembers about a connected account, so it can reconnect one.
//!
//! Split from `lib.rs`, which is the FFI object and its lifecycle: this is a value type three
//! other modules read (`account_registry`, `token_sink`, `boot`). It is also the only layer that
//! knows which protocol a `dyn Provider` actually speaks, which is why the "what kind of account
//! is this" answers live on it.

use std::sync::Arc;

use mailcal_account::{
    AccountConfig, GoogleConfig, GraphTokenSource, ImapConnections, JmapAccountConfig,
    MicrosoftConfig,
};

/// An IMAP account's config, connections and (for an OAuth account) token source, borrowed.
pub(crate) type ImapParts<'a> = (
    &'a AccountConfig,
    &'a Arc<ImapConnections>,
    Option<&'a Arc<GraphTokenSource>>,
);

/// One connected account's re-connection state, kept so the on-demand [`HostConnector`]
/// and a sync-depth change can re-open a provider for any of its folders after the fact.
/// An IMAP account carries its config; a Microsoft account carries its config plus the
/// shared, self-refreshing [`GraphTokenSource`] every one of its folder providers uses.
/// Both hold credentials in memory only (never logged; their `Debug` redacts secrets).
///
/// The IMAP variant is the wider one because it carries a whole standards config. Boxing it would
/// buy nothing: the registry holds one entry per account.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum ConnectedAccount {
    /// An IMAP/SMTP/CalDAV account and its connections.
    Imap {
        /// The persisted config (its refresh token is updated in place on rotation).
        config: AccountConfig,
        /// The account's IMAP connections, shared by every folder provider and push watch, so
        /// the account's socket count is the engine's budget however many folders are bound.
        connections: Arc<ImapConnections>,
        /// The shared token source every connection, watch and calendar of an **OAuth** account
        /// mints access tokens from; `None` for a password account, which has nothing to
        /// refresh.
        tokens: Option<Arc<GraphTokenSource>>,
        /// Whether its Nextcloud server offered Talk at the last connect.
        talk: crate::talk_offer::TalkOffer,
    },
    /// A Microsoft 365 (Graph/OAuth) account and its shared token source.
    Microsoft {
        /// The persisted config (its refresh token is updated in place on rotation).
        config: MicrosoftConfig,
        /// The shared token source every folder provider (and on-demand open) refreshes
        /// through.
        tokens: Arc<GraphTokenSource>,
    },
    /// A Google (Gmail + Google Calendar / OAuth) account and its shared token source. Like
    /// Microsoft it refreshes through the (provider-neutral) [`GraphTokenSource`], but its mail
    /// provider is account-global (one provider, no per-folder fan-out: the JMAP shape).
    Google {
        /// The persisted config (its refresh token is updated in place on the rare rotation).
        config: GoogleConfig,
        /// The shared token source the Gmail + calendar providers (and on-demand open) refresh
        /// through.
        tokens: Arc<GraphTokenSource>,
    },
    /// A JMAP account. Carries its config so an on-demand folder open can reconnect a
    /// provider (there are no per-folder providers; one covers the account), plus, for an
    /// **OAuth** JMAP account, the shared self-refreshing token source its mail and calendar
    /// providers mint access tokens from. `tokens` is `None` for a stored-secret account,
    /// which has nothing to refresh.
    Jmap {
        /// The persisted config (its refresh token is updated in place on rotation).
        config: JmapAccountConfig,
        /// The shared token source, for an OAuth account only.
        tokens: Option<Arc<GraphTokenSource>>,
        /// What its session offered at the last dial.
        session: crate::jmap_session::JmapSession,
    },
}

impl ConnectedAccount {
    /// The account provider family, safe for diagnostic logs because it names only the
    /// protocol/provider kind, not an endpoint or user identity.
    pub(crate) const fn account_type(&self) -> &'static str {
        match self {
            Self::Imap { .. } => "imap",
            Self::Microsoft { .. } => "graph",
            Self::Google { .. } => "google",
            Self::Jmap { .. } => "jmap",
        }
    }

    /// What a dial of this account connects, for a log line about it: [`Self::account_type`],
    /// except for an IMAP-kind account not used for mail, which dials only its calendar and
    /// address book servers.
    pub(crate) fn dialled(&self) -> &'static str {
        match self {
            Self::Imap { config, .. }
                if !config
                    .capabilities()
                    .contains(mailcal_account::Capability::Mail) =>
            {
                "caldav/carddav"
            }
            _ => self.account_type(),
        }
    }

    /// The same provider family, as the core's analytics protocol. Safe for the same reason
    /// [`Self::account_type`] is: it names the protocol and nothing else. This binding layer is
    /// the only layer that knows which protocol a `dyn Provider` actually speaks, so it is the
    /// only layer that can answer this; hence `App::set_accounts`.
    pub(crate) const fn protocol(&self) -> mailcal_app::Protocol {
        match self {
            Self::Imap { .. } => mailcal_app::Protocol::Imap,
            Self::Microsoft { .. } => mailcal_app::Protocol::Graph,
            Self::Google { .. } => mailcal_app::Protocol::Google,
            Self::Jmap { .. } => mailcal_app::Protocol::Jmap,
        }
    }

    /// How the account signs in.
    pub(crate) fn sign_in_method(&self) -> crate::SignInMethod {
        match self {
            Self::Imap { config, .. } if config.is_oauth() || config.nextcloud.is_some() => {
                crate::SignInMethod::Provider
            }
            Self::Jmap { config, .. } if config.is_oauth() => crate::SignInMethod::Provider,
            Self::Imap { .. } | Self::Jmap { .. } => crate::SignInMethod::Password,
            Self::Microsoft { .. } | Self::Google { .. } => crate::SignInMethod::Provider,
        }
    }

    /// The same provider family as the host-facing [`AccountProvider`], which is what a host
    /// needs to know to re-run a sign-in the server has stopped accepting. Like
    /// [`Self::account_type`] it names only the family, never an endpoint or identity.
    ///
    /// JMAP splits in two, because JMAP is the one kind whose remedy is not decided by the
    /// protocol: an account connected by **signing in** can re-run that sign-in in place, while
    /// one holding a pasted password/API token has no browser flow at all and must be re-entered
    /// in Settings. Only the account's own config knows which it is.
    pub(crate) fn provider(&self) -> crate::AccountProvider {
        match self {
            Self::Imap { config, .. } if config.is_oauth() => crate::AccountProvider::ImapOauth,
            Self::Imap { .. } => crate::AccountProvider::Password,
            Self::Microsoft { .. } => crate::AccountProvider::Microsoft,
            Self::Google { .. } => crate::AccountProvider::Google,
            Self::Jmap { config, .. } if config.is_oauth() => crate::AccountProvider::JmapOauth,
            Self::Jmap { .. } => crate::AccountProvider::Jmap,
        }
    }

    /// The keys every kind shares: pinned id, capabilities and links.
    pub(crate) const fn shape(&self) -> &mailcal_account::AccountShape {
        match self {
            Self::Imap { config, .. } => &config.shape,
            Self::Microsoft { config, .. } => &config.shape,
            Self::Google { config, .. } => &config.shape,
            Self::Jmap { config, .. } => &config.shape,
        }
    }

    /// The address the account is known by: the signed-in address, or a standards account's
    /// login.
    pub(crate) fn identity(&self) -> engine_api::EmailAddress {
        match self {
            Self::Imap { config, .. } => engine_api::EmailAddress::new(config.address().to_owned()),
            Self::Microsoft { config, .. } => config.identity(),
            Self::Google { config, .. } => config.identity(),
            Self::Jmap { config, .. } => config.identity(),
        }
    }

    /// The account's id, pinned or derived; `None` only for a config no id can be derived from.
    pub(crate) fn account_id(&self) -> Option<engine_api::AccountId> {
        match self {
            Self::Imap { config, .. } => config.account_id().ok(),
            Self::Microsoft { config, .. } => config.account_id().ok(),
            Self::Google { config, .. } => config.account_id().ok(),
            Self::Jmap { config, .. } => config.account_id().ok(),
        }
    }

    /// The id the account's own settings derive, whatever id is pinned; `None` when none derives.
    pub(crate) fn derived_account_id(&self) -> Option<engine_api::AccountId> {
        match self {
            Self::Imap { config, .. } => config.derived_account_id().ok(),
            Self::Microsoft { config, .. } => config.derived_account_id().ok(),
            Self::Google { config, .. } => config.derived_account_id().ok(),
            Self::Jmap { config, .. } => config.derived_account_id().ok(),
        }
    }

    /// The same keys, to change in place.
    pub(crate) const fn shape_mut(&mut self) -> &mut mailcal_account::AccountShape {
        match self {
            Self::Imap { config, .. } => &mut config.shape,
            Self::Microsoft { config, .. } => &mut config.shape,
            Self::Google { config, .. } => &mut config.shape,
            Self::Jmap { config, .. } => &mut config.shape,
        }
    }

    /// The refresh token of its grant; `None` for an account that signs in with a password.
    pub(crate) fn refresh_token(&self) -> Option<&mailcal_account::Secret> {
        match self {
            Self::Imap { config, .. } => config.oauth.as_ref().map(|grant| &grant.refresh_token),
            Self::Microsoft { config, .. } => Some(&config.refresh_token),
            Self::Google { config, .. } => Some(&config.refresh_token),
            Self::Jmap { config, .. } => config.oauth.as_ref().map(|grant| &grant.refresh_token),
        }
    }

    /// The same token, to replace.
    pub(crate) fn refresh_token_mut(&mut self) -> Option<&mut mailcal_account::Secret> {
        match self {
            Self::Imap { config, .. } => {
                config.oauth.as_mut().map(|grant| &mut grant.refresh_token)
            }
            Self::Microsoft { config, .. } => Some(&mut config.refresh_token),
            Self::Google { config, .. } => Some(&mut config.refresh_token),
            Self::Jmap { config, .. } => {
                config.oauth.as_mut().map(|grant| &mut grant.refresh_token)
            }
        }
    }

    /// The uses its provider's grant does not cover, for a kind that says so.
    pub(crate) fn withheld(&self) -> mailcal_account::Capabilities {
        match self {
            Self::Microsoft { config, .. } => config.withheld_capabilities(),
            Self::Google { config, .. } => config.withheld_capabilities(),
            Self::Imap { .. } | Self::Jmap { .. } => mailcal_account::Capabilities::default(),
        }
    }

    /// The config as the host's store keeps it.
    pub(crate) fn to_toml(&self) -> Result<String, mailcal_account::ConfigError> {
        match self {
            Self::Imap { config, .. } => config.to_toml(),
            Self::Microsoft { config, .. } => config.to_toml(),
            Self::Google { config, .. } => config.to_toml(),
            Self::Jmap { config, .. } => config.to_toml(),
        }
    }

    /// Its config, when Settings can edit its servers and login: an account that signs in with a
    /// password to servers of its own. A Nextcloud-issued password works under the login it was
    /// issued for and no other.
    pub(crate) fn editable_servers(&self) -> Option<&mailcal_account::AccountConfig> {
        match self {
            Self::Imap { config, .. } if !config.is_oauth() && config.nextcloud.is_none() => {
                Some(config)
            }
            _ => None,
        }
    }

    /// What Settings → Accounts lists about the account `id`. A use its server offers none of
    /// counts as not used, whatever was chosen, so a link may fill it.
    pub(crate) fn facts(&self, id: &str) -> crate::accounts_view::AccountFacts {
        let lacks = self.lacks();
        let chosen: mailcal_account::Capabilities = self
            .capabilities()
            .iter()
            .filter(|&capability| !lacks.contains(capability))
            .collect();
        let (kind, files_invitations) = match self {
            Self::Imap { config, .. } if chosen.contains(mailcal_account::Capability::Mail) => {
                (crate::AccountKind::Imap, config.caldav.is_some())
            }
            Self::Imap { config, .. } => (crate::AccountKind::Dav, config.caldav.is_some()),
            Self::Microsoft { .. } => (crate::AccountKind::Microsoft, false),
            Self::Google { .. } => (crate::AccountKind::Google, false),
            Self::Jmap { .. } => (crate::AccountKind::Jmap, false),
        };
        let withheld = self.withheld();
        crate::accounts_view::AccountFacts {
            id: id.to_owned(),
            address: self.identity().email,
            kind,
            sign_in: self.sign_in_method(),
            offered: self.offered(),
            chosen,
            withheld,
            lacks,
            files_invitations,
            links: self.shape().links.clone(),
            calendar_addresses: Vec::new(),
            nextcloud: matches!(self, Self::Imap { config, .. } if config.nextcloud.is_some()),
            dav_servers: match self {
                Self::Imap { config, .. } if config.imap.is_some() => dav_servers(config),
                _ => Vec::new(),
            },
            server: match self {
                Self::Imap { config, .. } => config.imap.as_ref().map_or_else(
                    || {
                        config
                            .caldav
                            .as_ref()
                            .map(|caldav| caldav.base_url.as_str())
                            .or(config
                                .carddav
                                .as_ref()
                                .map(|carddav| carddav.base_url.as_str()))
                            .and_then(crate::accounts_view::host_of)
                    },
                    |imap| Some(imap.server_name.clone()),
                ),
                Self::Jmap { config, .. } => crate::accounts_view::host_of(&config.base_url),
                Self::Microsoft { .. } | Self::Google { .. } => None,
            },
        }
    }

    /// The uses the account's server offers none of: what a JMAP session left out at the last
    /// dial, and video meetings on a Nextcloud server that had no Talk for the account at its
    /// last connect. Empty for every other kind, whose servers are the ones configured.
    pub(crate) fn lacks(&self) -> mailcal_account::Capabilities {
        match self {
            Self::Jmap { session, .. } => session.lacks(),
            Self::Imap { talk, .. } if talk.lacking() => [mailcal_account::Capability::Meetings]
                .into_iter()
                .collect(),
            Self::Imap { .. } | Self::Microsoft { .. } | Self::Google { .. } => {
                mailcal_account::Capabilities::default()
            }
        }
    }

    /// What the account is used for: its stored choice, or what its kind has always meant.
    pub(crate) fn capabilities(&self) -> mailcal_account::Capabilities {
        match self {
            Self::Imap { config, .. } => config.capabilities(),
            Self::Microsoft { config, .. } => config.capabilities(),
            Self::Google { config, .. } => config.capabilities(),
            Self::Jmap { config, .. } => config.capabilities(),
        }
    }

    /// What the account can be used for: colleagues on a Microsoft or Google account that is not
    /// a personal one, and video meetings on a Microsoft work account or an account a Nextcloud
    /// sign-in made, beside the mail, calendar and contacts every kind offers.
    pub(crate) fn offered(&self) -> mailcal_account::Capabilities {
        use mailcal_account::Capability;
        let standard = [Capability::Mail, Capability::Calendar, Capability::Contacts];
        match self {
            Self::Microsoft { config, .. } => config.offered(),
            Self::Google { config, .. } => config.offered(),
            Self::Imap { config, .. } if config.nextcloud.is_some() => {
                standard.into_iter().chain([Capability::Meetings]).collect()
            }
            Self::Imap { .. } | Self::Jmap { .. } => standard.into_iter().collect(),
        }
    }

    /// What the account opens: what it is used for, less what a Microsoft or Google grant
    /// withholds. Every other kind opens all of what it is used for.
    pub(crate) fn opened_capabilities(&self) -> mailcal_account::Capabilities {
        match self {
            Self::Microsoft { config, .. } => {
                crate::consent::opened(&config.capabilities(), &config.withheld_capabilities())
            }
            Self::Google { config, .. } => {
                crate::consent::opened(&config.capabilities(), &config.withheld_capabilities())
            }
            Self::Imap { .. } | Self::Jmap { .. } => self.capabilities(),
        }
    }

    /// A newly registered IMAP account, with connections of its own: nothing is connected until
    /// the first dial or watch.
    pub(crate) fn imap_account(
        config: AccountConfig,
        tokens: Option<Arc<GraphTokenSource>>,
    ) -> Self {
        Self::Imap {
            config,
            connections: ImapConnections::new(),
            tokens,
            talk: crate::talk_offer::TalkOffer::default(),
        }
    }

    /// The IMAP config, connections and token source, or `None` for a Microsoft/JMAP account and
    /// for an IMAP account not used for mail: so an IMAP-only path (an `IDLE` watch) can skip
    /// entries with no mailbox to watch.
    ///
    /// They travel together because every IMAP dial needs all three: a watch that took the
    /// config alone would authenticate an OAuth account with nothing at all.
    pub(crate) fn imap(&self) -> Option<ImapParts<'_>> {
        match self {
            Self::Imap {
                config,
                connections,
                tokens,
                ..
            } if config
                .capabilities()
                .contains(mailcal_account::Capability::Mail) =>
            {
                Some((config, connections, tokens.as_ref()))
            }
            Self::Imap { .. } => None,
            Self::Microsoft { .. } | Self::Google { .. } | Self::Jmap { .. } => None,
        }
    }
}

/// A mailbox's calendar server and the address book's, the address book taking the calendar's
/// when it has none of its own.
fn dav_servers(config: &mailcal_account::AccountConfig) -> Vec<crate::accounts_view::DavServer> {
    let calendar = config
        .caldav
        .as_ref()
        .map(|caldav| crate::accounts_view::DavServer {
            capability: mailcal_account::Capability::Calendar,
            base_url: caldav.base_url.clone(),
            username: caldav.username.clone(),
        });
    let contacts = config
        .carddav
        .as_ref()
        .map(|carddav| (carddav.base_url.clone(), carddav.username.clone()))
        .or_else(|| {
            config
                .caldav
                .as_ref()
                .map(|caldav| (caldav.base_url.clone(), caldav.username.clone()))
        })
        .map(|(base_url, username)| crate::accounts_view::DavServer {
            capability: mailcal_account::Capability::Contacts,
            base_url,
            username,
        });
    calendar.into_iter().chain(contacts).collect()
}
