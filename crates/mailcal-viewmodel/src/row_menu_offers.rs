//! Which accounts offer the row menu's items that only some accounts have.

use crate::labels::LabelLook;

/// Which accounts (by id) offer what a row menu puts there only for them: Create rule
/// (`docs/mail-rules.md`) and Labels (`docs/labels.md`).
#[derive(Clone, Copy)]
pub struct AccountOffers<'a> {
    /// Whether an account offers mail rules.
    pub rules: &'a dyn Fn(&str) -> bool,
    /// The labels an account lists, in its order, where it offers labels; `None` where it
    /// offers none.
    pub labels: &'a dyn Fn(&str) -> Option<Vec<LabelLook>>,
}

impl std::fmt::Debug for AccountOffers<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountOffers").finish_non_exhaustive()
    }
}

impl AccountOffers<'_> {
    /// Accounts that offer nothing: a menu without Create rule and Labels.
    pub const NONE: AccountOffers<'static> = AccountOffers {
        rules: &|_| false,
        labels: &|_| None,
    };
}
