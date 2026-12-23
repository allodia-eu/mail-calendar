//! What a test asks the registry that nothing else does.

use mailcal_account::SignInNumber;

use super::{AccountRegistry, opened::SignIn};

impl AccountRegistry {
    /// The sign-in `id` has.
    pub(crate) fn sign_in(&self, id: &str) -> SignInNumber {
        let entries = self.entries();
        entries.sign_ins.get(id).expect("registered").number()
    }

    /// The sign-in of `id` whose refresh token is `held`, the one it has or one being tried; a
    /// number no account has when there is none, as one it no longer has would be.
    pub(crate) fn sign_in_holding(&self, id: &str, held: &str) -> SignInNumber {
        let entries = self.entries();
        let current = entries.get(id).zip(entries.sign_ins.get(id));
        let trials = entries.trials.iter().filter(|trial| trial.id == id);
        trials
            .map(|trial| (&trial.stored, &trial.sign_in))
            .chain(current)
            .find(|(stored, _)| {
                let mut stored = (*stored).clone();
                stored
                    .refresh_token_mut()
                    .is_some_and(|token| token.expose() == held)
            })
            .map_or_else(SignInNumber::next, |(_, sign_in)| SignIn::number(sign_in))
    }
}
