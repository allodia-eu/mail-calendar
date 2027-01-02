//! Replacing a dead credential in place without removing the account or its persisted mail.

use std::sync::Arc;

use engine_api::AccountId;
use mailcal_account::{AccountShape, Capability};

use crate::{
    MailcalApp, MailcalError,
    account_registry::{Registered, SignIn},
    account_sign_in::Replacement,
    boot, connection_log,
};

impl MailcalApp {
    /// Replaces the password or pasted JMAP secret of `account_id`, after proving it connects.
    /// The account keeps its identity, settings, cached mail, and switcher position; the core
    /// writes the accepted credential through its
    /// [`AccountCredentialStore`](crate::AccountCredentialStore) and runs a catch-up refresh.
    ///
    /// **Blocking** (provider connect). Not exported: a client sends a typed password as
    /// `AccountPageIntent::UsePassword`, which runs this off its thread.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] for an unknown or OAuth account, an empty secret, or a
    /// replacement that would change the account id. Returns [`MailcalError::SignInRefused`] when
    /// the server refuses the candidate, and [`MailcalError::Connect`] when it cannot be reached
    /// or the secure store cannot persist it. The existing registry entry and stored credential
    /// remain unchanged on every failure.
    pub fn replace_account_secret(
        &self,
        account_id: String,
        secret: String,
    ) -> Result<(), MailcalError> {
        let config_toml = self
            .registry
            .replacement_secret_toml(&account_id, &secret)
            .map_err(MailcalError::Config)?;
        let prepared = self.prepare_account(boot::StoredConfig::parse(&config_toml)?)?;
        self.install_repaired_account(&account_id, prepared, "stored credential")
    }
}

impl MailcalApp {
    /// Prepares `config`, an account being added or given another credential or other servers, on
    /// the credential its grant [has](crate::account_registry::AccountRegistry::credential_of).
    /// Only an account read back from the host's store is prepared without this.
    pub(crate) fn prepare_account(
        &self,
        config: boot::StoredConfig,
    ) -> Result<boot::PreparedAccount, MailcalError> {
        let sign_in = config
            .refresh_token()
            .map(|token| SignIn::Grant(self.registry.credential_of(token)));
        config.prepare(
            &crate::token_sink::token_sink(&self.credential_store),
            sign_in,
        )
    }

    /// Validates, persists and installs a prepared replacement, shared by browser JMAP re-auth and
    /// password/API-token repair so the two cannot disagree on rollback or account preservation.
    pub(crate) fn install_repaired_account(
        &self,
        account_id: &str,
        prepared: boot::PreparedAccount,
        family: &'static str,
    ) -> Result<(), MailcalError> {
        let registered = self.try_replacement(account_id, prepared)?;
        self.install_replacement(registered, family, &[], None, &[])
    }

    /// Registers `prepared`, a replacement for `account_id`, to be tried.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::DifferentAccount`] when it is another account.
    pub(crate) fn try_replacement(
        &self,
        account_id: &str,
        prepared: boot::PreparedAccount,
    ) -> Result<Registered, MailcalError> {
        if prepared.account.id.as_str() != account_id {
            return Err(MailcalError::DifferentAccount);
        }
        Ok(self
            .registry
            .pre_register(account_id.to_owned(), prepared.opened))
    }

    /// [`Self::install_repaired_account`] for a grant a browser sign-in just issued, which must
    /// open `address`'s own mailbox: the consent page lets a person pick another account at the
    /// same provider, and a server that names none in its token response says so only through
    /// the identities of the session the grant opens.
    pub(crate) fn install_signed_in_account(
        &self,
        account_id: &str,
        prepared: boot::PreparedAccount,
        family: &'static str,
        address: &str,
    ) -> Result<(), MailcalError> {
        let registered = self.try_replacement(account_id, prepared)?;
        self.install_replacement(registered, family, &[], Some(address), &[])
    }

    /// [`Self::install_repaired_account`], forgetting `forget` once the replacement has connected
    /// and been stored and before it syncs: the domains whose server it moved to another host.
    /// Each use in `must_connect` has to connect beside the account, or nothing is stored.
    pub(crate) fn install_replacement(
        &self,
        registered: Registered,
        family: &'static str,
        forget: &[engine_api::SearchDomain],
        mailbox: Option<&str>,
        must_connect: &[Capability],
    ) -> Result<(), MailcalError> {
        let account_id = registered.id();
        let id =
            AccountId::try_from(account_id).map_err(|err| MailcalError::Config(err.to_string()))?;
        let Some(dial) = self.registry.dial_registered(&registered) else {
            return Err(MailcalError::Config(
                "the account could not be registered before connecting".to_owned(),
            ));
        };
        let outcome = match self
            .runtime
            .block_on(|| dial.run(&id, self.device_zone.clone()))
        {
            Ok(outcome) => outcome,
            Err(error) => {
                log::warn!(
                    "credential repair: [{}] the {family} replacement did not connect ({error}); \
                     the account and its stored credential are unchanged",
                    mailcal_account::account_log_handle(account_id),
                );
                return Err(MailcalError::from(error));
            }
        };
        if let Some(address) = mailbox
            && self.opens_another_mailbox(&id, &outcome.account, address)
        {
            log::warn!(
                "credential repair: [{}] the sign-in opened another mailbox; discarding it",
                mailcal_account::account_log_handle(account_id),
            );
            return Err(MailcalError::DifferentAccount);
        }
        if let Some(error) = unconnected(outcome.use_problems, must_connect) {
            log::warn!(
                "credential repair: [{}] a use the {family} replacement moved did not connect; \
                 the account is unchanged",
                mailcal_account::account_log_handle(account_id),
            );
            return Err(error);
        }
        self.keep_registered(&registered)?;
        // Which ways in the server takes depends on the way in the account has, which may have
        // just changed: its page asks again.
        self.account_work.sign_in.forget(account_id);
        // Only once committed: a principal learned by a replacement that was rolled back would
        // start the next connect of the account it did not replace.
        self.registry.learn_dav_starts(account_id, &outcome.learned);
        self.registry
            .note_dav_dialled(account_id, std::time::Instant::now());
        self.app.note_use_problems(&id, outcome.use_problems);
        // As a reconnect does: a calendar that came up retracts the prompt to re-consent for it,
        // and one the grant still withholds raises it.
        if outcome.account.calendar_provider.is_none() {
            if outcome.calendar_reauth_required {
                self.app.note_calendar_reauth_required(&id);
            }
        } else {
            self.app.clear_calendar_reauth_required(&id);
        }
        if !forget.is_empty() {
            self.list_without_providers(&id);
            for &domain in forget {
                let app = Arc::clone(&self.app);
                let forgotten = id.clone();
                self.runtime.block_on(|| async move {
                    app.forget_account_domain(&forgotten, domain).await;
                });
            }
        }
        self.refresh_analytics_accounts();
        connection_log::log_account_connection_info("reauth", family, &outcome.account);
        let app = Arc::clone(&self.app);
        self.runtime
            .block_on(|| async move { app.add_account_deferred(outcome.account).await });
        self.app.clear_signin_expired(&id);
        self.app.clear_insecure_server(&id);
        self.disconnected
            .lock()
            .expect("disconnected mutex poisoned")
            .remove(account_id);
        self.refresh_background(account_id);
        self.redial_shared_stores(account_id);
        let app_sync = Arc::clone(&self.app);
        self.runtime
            .spawn(async move { app_sync.refresh_repaired_account(&id).await });
        log::info!("credential repair: {family} account connected and stored; catch-up running");
        Ok(())
    }

    /// Whether the mail session `account` just opened names identities without `address`.
    fn opens_another_mailbox(
        &self,
        id: &engine_api::AccountId,
        account: &mailcal_app::Account<Box<dyn engine_api::Provider>>,
        address: &str,
    ) -> bool {
        let Some(provider) = account.providers.first() else {
            return false;
        };
        let app = Arc::clone(&self.app);
        self.runtime
            .block_on(|| async move { app.sends_as(provider, id, address).await })
            == Some(false)
    }
}

/// The first use in `required` that `problems` says did not connect, as the error that says so.
pub(crate) fn unconnected(
    problems: mailcal_app::UseProblems,
    required: &[Capability],
) -> Option<MailcalError> {
    required.iter().find_map(|&capability| {
        let problem = match capability {
            Capability::Calendar => problems.calendar,
            Capability::Contacts => problems.contacts,
            _ => None,
        }?;
        Some(MailcalError::UseNotConnected {
            capability: capability.into(),
            problem: problem.into(),
        })
    })
}

impl MailcalApp {
    /// Connects `account_id` with `replacement`, then stores it and installs it in place of the
    /// account's registry entry, deleting what the device holds of each of `forget`; on any
    /// failure the account keeps what it had. `since` is the settings `replacement` was made from
    /// when it changes any of them ([`OpenedAccount::since`](crate::account_registry::OpenedAccount)).
    pub(crate) fn install_credential(
        &self,
        account_id: &str,
        replacement: Replacement,
        since: Option<AccountShape>,
        forget: &[engine_api::SearchDomain],
    ) -> Result<(), MailcalError> {
        let (config_toml, grant, address) = match &replacement {
            Replacement::Imap(config) => (
                config.to_toml(),
                config.is_oauth(),
                config.username().to_owned(),
            ),
            Replacement::Jmap(config) => {
                (config.to_toml(), config.is_oauth(), config.email.clone())
            }
        };
        let config_toml = config_toml.map_err(|err| MailcalError::Config(err.to_string()))?;
        let mut prepared = self.prepare_account(boot::StoredConfig::parse(&config_toml)?)?;
        prepared.opened.since = since;
        let registered = self.try_replacement(account_id, prepared)?;
        // A grant must open this account's own mailbox: a browser sign-in lets a person pick
        // another.
        let mailbox = grant.then_some(address.as_str());
        self.install_replacement(registered, "sign-in", forget, mailbox, &[])?;
        self.app.accounts_changed();
        log::info!(
            "sign-in: [{}] now signs in {}",
            mailcal_account::account_log_handle(account_id),
            if grant {
                "through its provider"
            } else {
                "with a password"
            },
        );
        Ok(())
    }
}
