//! Recording whether a Microsoft or Google account is a personal one, once its provider has said.

use engine_api::{AccountId, Affiliation};

use super::AccountRegistry;
use crate::ConnectedAccount;

impl AccountRegistry {
    /// Records `affiliation` on `id` and on what is being tried in its place, and answers with the
    /// provider family it signs in at (`graph`, `google`) for the log.
    ///
    /// `None` when there is nothing to store: the account is gone, is neither a Microsoft nor a
    /// Google one, or already holds that answer.
    pub(crate) fn record_affiliation(
        &self,
        id: &AccountId,
        affiliation: &Affiliation,
    ) -> Option<&'static str> {
        let mut entries = self.entries();
        let mut family = None;
        for entry in entries.every_one_of(id.as_str()) {
            let kind = entry.account_type();
            let stored = match entry {
                ConnectedAccount::Microsoft { config, .. } => &mut config.affiliation,
                ConnectedAccount::Google { config, .. } => &mut config.affiliation,
                ConnectedAccount::Imap { .. } | ConnectedAccount::Jmap { .. } => continue,
            };
            if stored.as_ref() != Some(affiliation) {
                *stored = Some(affiliation.clone());
                family = Some(kind);
            }
        }
        family
    }
}
