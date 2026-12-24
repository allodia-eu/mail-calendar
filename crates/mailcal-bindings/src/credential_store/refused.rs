//! Offering the host's store again what it refused.
//!
//! A renewed token is the only one its server still accepts, so an account whose last document was
//! refused works until the app closes and asks to be signed in again after that. A store refuses
//! for reasons that pass (a locked keychain, a full disk), so the document is offered again after
//! a growing wait, and once more where the app closes or a core ends ([`super::closing`]). One a
//! person declined is offered once more after the longest wait, and after that only with the next
//! write of its account and as the app closes. A notice stands meanwhile, whose Retry offers it at
//! once ([`CredentialWrites::offer_now`]). Once somebody has declined one, no other that was
//! declined before is offered until the next round, so nobody is asked twice in a row. An erase the
//! store refused is made again in the same way: what is left there would be an account again at the
//! next launch.

use std::{sync::Arc, thread, time::Duration};

use super::CredentialWrites;
use crate::account_registry::{Offer, Offering, Owed};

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
            while !self.documents().every_refused(Offer::OnceMore).is_empty() {
                if self
                    .documents()
                    .every_refused(Offer::NotDeclined)
                    .is_empty()
                {
                    wait = LONGEST_WAIT;
                }
                tokio::select! {
                    // A refusal that came in time starts the waits again, however late it is seen.
                    biased;
                    refusal = refusals.changed() => match refusal {
                        Ok(()) => wait = FIRST_WAIT,
                        Err(_) => return,
                    },
                    () = self.pause(wait) => {
                        // Not here: a store that does not answer would hold up the end of the
                        // runtime, and with it whoever closes the app.
                        let (under_way, ended) = tokio::sync::oneshot::channel::<()>();
                        let offer = if wait < LONGEST_WAIT {
                            Offer::NotDeclined
                        } else {
                            Offer::OnceMore
                        };
                        self.store_refused_apart(offer, under_way);
                        let _ = ended.await;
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

    /// Offers the store each refused document and erase of `offer` once. After an answer that a
    /// person declined, those declined before are left for another time. So they are while the
    /// store is being offered an account by somebody else, who may be asking a person about it.
    pub(crate) fn store_refused(&self, mut offer: Offer) {
        for id in self.documents().every_refused(offer) {
            if self.documents().is_offering() {
                offer = Offer::NotDeclined;
            }
            if let Some(offering) = self.documents().begin_offer(&id, offer)
                && self.offer_again(&id, offer, &offering)
            {
                offer = Offer::NotDeclined;
            }
        }
    }

    /// Offers the store `id` again because a person asked for it, however often it was declined,
    /// and then runs `ended`. On a thread of its own: the store may ask them, and wait for the
    /// answer. When the system starts no thread, `ended` runs here and nothing was offered.
    /// Nothing happens while `id` is being offered already, nor when nothing of it is still to be
    /// stored.
    pub(crate) fn offer_now(self: &Arc<Self>, id: &str, ended: impl Fn() + Send + Sync + 'static) {
        let Some(offering) = self.documents().begin_offer(id, Offer::Everything) else {
            return;
        };
        let (writes, id) = (Arc::clone(self), id.to_owned());
        let ended = Arc::new(ended);
        let answered = Arc::clone(&ended);
        let started = apart(move || {
            writes.offer_again(&id, Offer::Everything, &offering);
            drop(offering);
            answered();
        });
        if !started {
            ended();
        }
    }

    /// Offers the store what it refused of `id`, if that is in `offer`. Under the account's lock,
    /// and it is the last one there is by then, so it never goes over a newer one. Answers whether
    /// a person declined it.
    fn offer_again(&self, id: &str, offer: Offer, _offering: &Offering) -> bool {
        let mut declined = false;
        let news = self.changing(id, || {
            let owed = self.documents().owed(id, offer)?;
            let times = self.documents().refused(id);
            let answer = match &owed {
                Owed::Store(document) => self.write(id, document),
                Owed::Erase => self.erase_stored(id),
            };
            match answer {
                Ok(()) => {
                    if matches!(owed, Owed::Store(_)) {
                        self.documents().taken(id);
                    }
                    Some(Ok(taken_line(&owed, times)))
                }
                Err(err) => {
                    declined = err.is_declined();
                    let news = self.documents().count_refusal(id, declined, offer);
                    news.then(|| Err(format!("{err}. {}", self.tried_again(id))))
                }
            }
        });
        let handle = mailcal_account::account_log_handle(id);
        match news {
            Some(Ok(taken)) => log::info!("credentials: [{handle}] {taken}"),
            Some(Err(refused)) => log::warn!("credentials: [{handle}] {refused}"),
            None => {}
        }
        declined
    }

    /// What becomes of `id`, which could not be stored or erased just now, for the log.
    pub(crate) fn tried_again(&self, id: &str) -> &'static str {
        if self.documents().is_declined(id) {
            "It was declined, so it is tried once more in a few minutes, and after that only with the \
             next change to this account, when somebody asks for it in the app, and as the app closes"
        } else {
            "It is tried again by itself"
        }
    }

    /// Whether what [`Self::tried_again`] says of `id` has been reported.
    pub(crate) fn refused_before(&self, id: &str) -> bool {
        !self.documents().is_news(id)
    }
}

/// Runs `offers`, which offers the store what it refused, on a thread of its own. Answers whether
/// the system started one; if not, what was refused stays so.
pub(super) fn apart(offers: impl FnOnce() + Send + 'static) -> bool {
    let started = thread::Builder::new()
        .name("mailcal-store-refused".to_owned())
        .spawn(offers);
    if let Err(err) = &started {
        log::warn!(
            "credentials: a sign-in the secure store had refused could not be offered to it again \
             ({err})"
        );
    }
    started.is_ok()
}

/// That the store did what was `owed` after refusing it `times` time(s).
fn taken_line(owed: &Owed, times: u32) -> String {
    match owed {
        Owed::Store(_) => format!(
            "this device's secure store took this account's credential after refusing it {times} \
             time(s); it will still be here at the next launch"
        ),
        Owed::Erase => format!(
            "this device's secure store erased this removed account's credential after refusing \
             to {times} time(s)"
        ),
    }
}
