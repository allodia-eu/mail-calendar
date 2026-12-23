//! What a provider's answer to a refresh changes in the registry.

use engine_api::AccountId;
use mailcal_account::{Secret, SignInNumber};
use mailcal_oauth::GrantedScopes;

use super::{AccountRegistry, registered::Answered};
use crate::ConnectedAccount;

impl AccountRegistry {
    /// Advances the refresh token of `id`'s sign-in `sign_in` to `new_refresh_token`, answering
    /// with its provider family (`graph`, `google`, `jmap`, `imap`) for the log. A password has no
    /// token to advance, so nothing changes.
    ///
    /// The registry is the only holder of the durable half of a credential, so this is the only
    /// place a rotation is recorded, and it returns what it did rather than logging, so the sink
    /// owns the wording that reaches a user's device.
    pub(crate) fn rotate_refresh_token(
        &self,
        id: &AccountId,
        sign_in: SignInNumber,
        new_refresh_token: &str,
    ) -> Answered<&'static str> {
        let rotated = self.of_sign_in(id.as_str(), sign_in, |entry| {
            *entry.refresh_token_mut()? = Secret::new(new_refresh_token.to_owned());
            Some(entry.account_type())
        });
        match rotated {
            Answered::Changed(Some(family)) => Answered::Changed(family),
            Answered::Changed(None) | Answered::Superseded => Answered::Superseded,
            Answered::Unregistered => Answered::Unregistered,
        }
    }

    /// Records `granted` as the granted scopes of `id`'s sign-in `sign_in`, when it differs from
    /// what is stored, answering with its provider family for the log.
    ///
    /// `None` when there is nothing to store: the set is unchanged, the account has another
    /// sign-in by now, or it keeps no granted scopes (only Microsoft and Google do). Unchanged is
    /// the answer on almost every refresh, and a store write per refresh is a keychain prompt on
    /// some hosts.
    pub(crate) fn record_granted_scopes(
        &self,
        id: &AccountId,
        sign_in: SignInNumber,
        granted: &GrantedScopes,
    ) -> Option<&'static str> {
        let changed = self.of_sign_in(id.as_str(), sign_in, |entry| {
            let family = entry.account_type();
            let withheld = entry.withheld();
            let stored = match entry {
                ConnectedAccount::Microsoft { config, .. } => &mut config.granted_scopes,
                ConnectedAccount::Google { config, .. } => &mut config.granted_scopes,
                ConnectedAccount::Jmap { .. } | ConnectedAccount::Imap { .. } => return None,
            };
            if stored.as_deref().is_some_and(|set| granted.same_as(set)) {
                return None;
            }
            *stored = Some(granted.as_slice().to_vec());
            self.note_widened(id.as_str(), &withheld, &entry.withheld());
            Some(family)
        });
        match changed {
            Answered::Changed(family) => family,
            Answered::Superseded | Answered::Unregistered => None,
        }
    }
}
