//! Writing an account's credential to the host's OS secure store, and erasing it again.
//!
//! Split from the registry itself because the two answer different questions: the registry holds
//! what this process knows, these four write what the *next* launch will know, and because both
//! halves grew past what one file under the 500-line cap can hold.
//!
//! The bytes are never a caller's: each write names the account, and
//! [`CredentialWrites`](crate::credential_store) serialises it. **Every write is logged here**,
//! successes too, or a support log shows a flawless sign-in and says nothing about whether the
//! credential ever reached the device.

use super::Registered;
use crate::{
    MailcalApp, MailcalError,
    credential_log::{self, CredentialOp},
};

impl MailcalApp {
    /// Stores the account `id` as the registry holds it; nothing for one that is not registered.
    ///
    /// Both outcomes are logged here, so no caller has to remember to report the write itself. A
    /// caller that adds what it means still should ([`Self::abandon_unstorable_account`]).
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Config`] if its config cannot be serialised, and
    /// [`MailcalError::Connect`] if the host's store refused the write.
    pub(crate) fn store_account(&self, id: &str) -> Result<(), MailcalError> {
        self.log_stored(id, self.credential_store.store_account(id))
    }

    /// Stores the account `registered` connected, in place of what was stored for it. When that
    /// fails the account is as it was before.
    ///
    /// # Errors
    ///
    /// As [`Self::store_account`], and [`MailcalError::Config`] when the account was removed
    /// while it connected.
    pub(crate) fn keep_registered(&self, registered: &Registered) -> Result<(), MailcalError> {
        let kept = self.credential_store.keep(registered);
        self.log_stored(registered.id(), kept.map(|()| true))
    }

    /// Puts back the account as it was before `registered`, whose connect failed, and stores it.
    /// A refusal is logged and left: the next write of the account stores it.
    pub(crate) fn give_up_registered(&self, registered: &Registered) {
        let _ = self.log_stored(registered.id(), self.credential_store.give_up(registered));
    }

    fn log_stored(&self, id: &str, stored: Result<bool, MailcalError>) -> Result<(), MailcalError> {
        match stored {
            Ok(written) => {
                if written {
                    log::info!("{}", credential_log::ok_line(CredentialOp::Store, id));
                }
                Ok(())
            }
            Err(err) => {
                log::error!(
                    "{}",
                    credential_log::refused_line(CredentialOp::Store, id, &err.to_string()),
                );
                Err(err)
            }
        }
    }

    /// Erases `id`'s entry from the host's secure store, so the account does not return at the
    /// next launch.
    ///
    /// # Errors
    ///
    /// Returns [`MailcalError::Connect`] if the host's store refused the delete. The account is
    /// already gone from the runtime by then; what survives is the stored credential, which comes
    /// back as an account at the next launch.
    pub(crate) fn delete_stored_credential(&self, id: &str) -> Result<(), MailcalError> {
        match self.credential_store.erase_account(id) {
            Ok(()) => {
                log::info!("{}", credential_log::ok_line(CredentialOp::Erase, id));
                Ok(())
            }
            // The caller (`remove_account`) says what this *means* for the account; this says
            // what happened, so the two read as one story and neither depends on the other
            // being written.
            Err(err) => {
                log::error!(
                    "{}",
                    credential_log::refused_line(CredentialOp::Erase, id, &err.to_string()),
                );
                Err(err)
            }
        }
    }

    /// Gives up on an account that connected but whose credential the host's store refused,
    /// after the caller has already put the registry back.
    ///
    /// The account is dropped rather than kept, and that is the deliberate half. Keeping it would
    /// hand the user a working mailbox that is simply *gone* after the next launch, with no
    /// moment at which anything was reported; whereas failing here fails on the setup surface
    /// the user is still looking at, where a retry is one tap away. For an OAuth account the
    /// grant stays minted on the server and is orphaned, which costs nothing: signing in again
    /// mints another.
    pub(crate) fn abandon_unstorable_account(
        &self,
        id: &str,
        protocol: mailcal_app::Protocol,
        err: &MailcalError,
    ) -> MailcalError {
        log::error!(
            "credentials: [{}] the account connected, but the host's store refused its credential \
             ({err}): the account is being dropped rather than left to disappear at the next \
             launch",
            mailcal_account::account_log_handle(id),
        );
        self.app.track(mailcal_app::Event::SetupFailed { protocol });
        MailcalError::Connect(format!(
            "the account connected, but its credential could not be saved to this device's \
             secure store ({err})",
        ))
    }
}
