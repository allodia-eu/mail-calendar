//! The order the facts are raised in. The core keeps them as sets, so the order they arrive in is
//! not the same twice; ties in rank are broken by the order a notice was first raised in, which
//! this makes stable.

use crate::UseOutage;

pub(super) fn sorted_insecure(
    accounts: &[(String, mailcal_account::InsecureCause)],
) -> Vec<(&str, mailcal_account::InsecureCause)> {
    let mut accounts: Vec<_> = accounts
        .iter()
        .map(|(id, cause)| (id.as_str(), *cause))
        .collect();
    accounts.sort_unstable_by_key(|(id, _)| *id);
    accounts
}

pub(super) fn sorted(accounts: &[String]) -> Vec<&str> {
    let mut accounts: Vec<&str> = accounts.iter().map(String::as_str).collect();
    accounts.sort_unstable();
    accounts
}

pub(super) fn sorted_outages(outages: &[UseOutage]) -> Vec<&UseOutage> {
    let mut outages: Vec<&UseOutage> = outages.iter().collect();
    outages.sort_by(|a, b| a.account_id.cmp(&b.account_id));
    outages
}
