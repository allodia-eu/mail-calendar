//! Offering the host's store again what it refused.
//!
//! A renewed token is the only one its server still accepts, so an account whose last document was
//! refused works until the app closes and asks to be signed in again after that. A store refuses
//! for reasons that pass (a locked keychain, a full disk), so the document is offered again after
//! a growing wait, and once more where a core ends.

use std::{sync::Arc, time::Duration};

use super::CredentialWrites;

/// The first wait, doubled after each refusal up to [`LONGEST_WAIT`].
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_mins(5);

impl CredentialWrites {
    /// Stores each refused document for as long as the core lives. A new refusal starts the waits
    /// again, whichever core of the process met it.
    pub(crate) async fn keep_trying(self: Arc<Self>) {
        let mut refusals = self.documents().refusals();
        loop {
            let mut wait = FIRST_WAIT;
            while !self.documents().every_refused().is_empty() {
                tokio::select! {
                    // A refusal that came in time starts the waits again, however late it is seen.
                    biased;
                    refusal = refusals.changed() => match refusal {
                        Ok(()) => wait = FIRST_WAIT,
                        Err(_) => return,
                    },
                    () = self.pause(wait) => {
                        self.store_refused();
                        wait = LONGEST_WAIT.min(wait * 2);
                    }
                }
            }
            if refusals.changed().await.is_err() {
                return;
            }
        }
    }

    async fn pause(&self, wait: Duration) {
        #[cfg(test)]
        if self.clock.pause(wait).await {
            return;
        }
        tokio::time::sleep(wait).await;
    }

    /// Offers the store each refused document once. Under the account's lock, and it is the last
    /// document there is by then, so it never goes over a newer one.
    pub(crate) fn store_refused(&self) {
        for id in self.documents().every_refused() {
            let taken = self.writing(&id, || {
                let document = self.documents().to_store_again(&id)?;
                if self.write(&id, &document).is_ok() {
                    return Some(self.documents().settle(&id));
                }
                self.documents().count_refusal(&id);
                None
            });
            if let Some(times) = taken {
                log::info!(
                    "credentials: [{}] this device's secure store took this account's credential \
                     after refusing it {times} time(s); it will still be here at the next launch",
                    mailcal_account::account_log_handle(&id),
                );
            }
        }
    }

    /// Whether the store had refused `id` before it did so last, which has been reported.
    pub(crate) fn refused_before(&self, id: &str) -> bool {
        self.documents().refused(id) > 1
    }
}
