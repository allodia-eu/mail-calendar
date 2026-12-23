//! What the launch takes from the keyring, and why a launch ends before it has a core.

use std::sync::Arc;

use mailcal_bindings::{LogLevel, Logger};

use crate::{
    secret_items::OpenFailure,
    secrets::{SecretStore, StoredAccounts},
};

/// Why the launch stopped before it had a core (`docs/boot-sequence.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LaunchFailure {
    /// The keyring did not answer, so what is stored in it is not known.
    AccountsUnreadable,
    /// The core did not open, or there is no keyring for it to use, with the reason.
    CoreFailed(String),
}

/// The keyring and what it holds, or the launch's end: a keyring that cannot be read is not an
/// empty one.
///
/// Its reason goes straight to `logger`, because the core that installs the log sink is not
/// opened, and not on screen, where it would mean nothing. It is shown when there is no sign of a
/// stored account, which the screen may then not claim.
pub(super) fn stored_accounts(
    opened: Result<SecretStore, OpenFailure>,
    logger: &dyn Logger,
) -> Result<(Arc<SecretStore>, StoredAccounts), LaunchFailure> {
    if let Err(failure) = &opened
        && !failure.may_hold_accounts
    {
        log_directly(
            logger,
            format!("there is no keyring to keep accounts in: {failure}"),
        );
        return Err(LaunchFailure::CoreFailed(failure.reason.clone()));
    }
    let read = opened
        .map_err(|failure| failure.reason)
        .and_then(|secrets| {
            let stored = secrets.load().map_err(|error| error.to_string())?;
            Ok((Arc::new(secrets), stored))
        });
    read.map_err(|error| {
        log_directly(
            logger,
            format!("the stored accounts could not be read, so none was opened: {error}"),
        );
        LaunchFailure::AccountsUnreadable
    })
}

/// The directory the core keeps its store in could not be made. Logged like
/// [`stored_accounts`]'s failure: this too is before the core.
pub(super) fn no_data_dir(error: &std::io::Error, logger: &dyn Logger) -> LaunchFailure {
    log_directly(
        logger,
        format!("the directory of the mail store could not be created: {error}"),
    );
    LaunchFailure::CoreFailed(error.to_string())
}

fn log_directly(logger: &dyn Logger, message: String) {
    logger.log(LogLevel::Error, "mailcal_linux::boot".to_owned(), message);
}

/// A launch the core, or what it needs, ended. The core has installed the log sink by the time its
/// constructor fails.
pub(super) fn core_failed(error: impl std::fmt::Display) -> LaunchFailure {
    log::error!("the core could not be opened: {error}");
    LaunchFailure::CoreFailed(error.to_string())
}

/// What is left to do about `stored` once the core has opened: log what went wrong in reading it,
/// and remove what is beyond recovery.
pub(super) fn after_the_core(secrets: &SecretStore, stored: &StoredAccounts) {
    for problem in &stored.problems {
        log::warn!("secrets: {problem}");
    }
    forget_cut_short(secrets, &stored.cut_short);
}

/// Removes the stored accounts a plain-text keyring cut short. A failure leaves them for the
/// next launch to try again, and never stops this one.
fn forget_cut_short(secrets: &SecretStore, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    match secrets.forget_cut_short(ids) {
        Ok(()) => log::warn!(
            "secrets: removed {} stored account(s) the keyring had cut short; each has to be added again",
            ids.len()
        ),
        Err(error) => log::warn!(
            "secrets: the stored accounts the keyring had cut short could not be removed ({error})"
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use mailcal_bindings::{LogLevel, Logger};

    use super::{LaunchFailure, stored_accounts};
    use crate::{
        secret_items::{ItemName, KeyringError, Listed, OpenFailure, SecretItems, Stored},
        secrets::SecretStore,
    };

    const REASON: &str = "Prompt was dismissed";

    /// A keyring whose unlock was refused.
    struct Locked;

    impl SecretItems for Locked {
        fn read(&self, _: ItemName<'_>) -> Result<Stored, KeyringError> {
            Err(KeyringError::Declined(REASON.to_owned()))
        }

        fn write(&self, _: ItemName<'_>, _: &[u8]) -> Result<(), KeyringError> {
            Err(KeyringError::Declined(REASON.to_owned()))
        }

        fn delete(&self, _: ItemName<'_>) -> Result<(), KeyringError> {
            Err(KeyringError::Declined(REASON.to_owned()))
        }

        fn account_ids(&self) -> Result<Listed, KeyringError> {
            Err(KeyringError::Declined(REASON.to_owned()))
        }
    }

    #[derive(Default)]
    struct Lines(Mutex<Vec<String>>);

    impl Logger for Lines {
        fn log(&self, _: LogLevel, _: String, message: String) {
            self.0.lock().expect("lines").push(message);
        }
    }

    fn refused(may_hold_accounts: bool) -> OpenFailure {
        OpenFailure {
            reason: REASON.to_owned(),
            may_hold_accounts,
        }
    }

    /// On a first run nothing is stored, so the screen says what is wrong and not that stored
    /// accounts could not be read.
    #[test]
    fn a_launch_without_a_keyring_claims_no_stored_accounts() {
        let lines = Lines::default();
        let failure = stored_accounts(Err(refused(false)), &lines).expect_err("no keyring");
        assert_eq!(failure, LaunchFailure::CoreFailed(REASON.to_owned()));
        assert_eq!(lines.0.into_inner().expect("lines").len(), 1);
    }

    /// Not an empty list, which would open the app on first-run setup; the log keeps the reason,
    /// which the screen does not show.
    #[test]
    fn a_keyring_that_cannot_be_opened_or_read_ends_the_launch() {
        for opened in [Err(refused(true)), Ok(SecretStore::over(Locked))] {
            let lines = Lines::default();
            let failure = stored_accounts(opened, &lines).expect_err("no accounts were read");
            assert_eq!(failure, LaunchFailure::AccountsUnreadable);
            let logged = lines.0.into_inner().expect("lines");
            assert!(
                logged.len() == 1 && logged[0].contains(REASON),
                "{logged:?}"
            );
        }
    }
}
