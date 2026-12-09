//! One person's detail as the pane draws it: every value, grouped, with the accounts that
//! supplied it, and the cards an edit or a delete could name.

use mailcal_bindings::{AccountRow, ContactDetail, ContactValue};

use super::model::display_name;
use crate::{l10n, ui::avatar::AvatarData};

/// One person's detail: every value, grouped, with the accounts that supplied it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PersonDetail {
    /// The person's id, which an edit carries so a card retired by a merge still resolves.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) avatar: AvatarData,
    pub(crate) groups: Vec<ValueGroup>,
    /// The accounts named under "Also in": empty unless this person really is a merge.
    pub(crate) accounts: Vec<String>,
    /// The cards this person can be edited through. Empty means every source is read-only,
    /// and the detail says so instead of offering an edit that would fail on press.
    pub(crate) editable: Vec<CardChoice>,
}

/// One card an edit could go to, labelled by the account the user knows it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CardChoice {
    pub(crate) account: String,
    pub(crate) card: String,
    pub(crate) label: String,
}

/// One headed group of values (the emails, the phone numbers, …).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValueGroup {
    pub(crate) heading: &'static str,
    pub(crate) values: Vec<ValueRow>,
}

/// One value and where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ValueRow {
    pub(crate) value: String,
    /// The accounts carrying it; empty for a person who is in only one, where naming it
    /// disambiguates nothing.
    pub(crate) accounts: String,
}

pub(super) fn build_detail(detail: &ContactDetail, accounts: &[AccountRow]) -> PersonDetail {
    let spans = detail.accounts.len() > 1;
    let mut groups = Vec::new();
    for (heading, values) in [
        (l10n::contacts_section_emails(), &detail.emails),
        (l10n::contacts_section_phones(), &detail.phones),
        (
            l10n::contacts_section_organizations(),
            &detail.organizations,
        ),
        (l10n::contacts_section_titles(), &detail.titles),
    ] {
        if let Some(group) = value_group(heading, values, accounts, spans) {
            groups.push(group);
        }
    }
    PersonDetail {
        id: detail.id.clone(),
        editable: detail
            .editable_cards
            .iter()
            .map(|card| CardChoice {
                account: card.account.clone(),
                card: card.card.clone(),
                label: account_label(&card.account, accounts),
            })
            .collect(),
        name: display_name(&detail.display_name),
        avatar: AvatarData::from(&detail.avatar),
        groups,
        // "Also in" is the *explanation* of the list row's "In N accounts", so it exists exactly
        // where that disclosure does and nowhere else.
        accounts: if spans {
            detail
                .accounts
                .iter()
                .map(|id| account_label(id, accounts))
                .collect()
        } else {
            Vec::new()
        },
    }
}

fn value_group(
    heading: &'static str,
    values: &[ContactValue],
    accounts: &[AccountRow],
    spans: bool,
) -> Option<ValueGroup> {
    if values.is_empty() {
        return None;
    }
    Some(ValueGroup {
        heading,
        values: values
            .iter()
            .map(|value| ValueRow {
                value: value.value.clone(),
                accounts: if spans {
                    value
                        .accounts
                        .iter()
                        .map(|id| account_label(id, accounts))
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    String::new()
                },
            })
            .collect(),
    })
}

/// The address the user knows an account by.
///
/// The core's ids are internal (`eva@example.test@jmap:127.0.0.1:12080`); showing one is both ugly
/// and a leak of how ids are built. An id whose account has since been removed falls back to
/// itself rather than vanishing; a value with no visible source is worse than an ugly one.
pub(super) fn account_label(id: &str, accounts: &[AccountRow]) -> String {
    accounts
        .iter()
        .find(|account| account.id == id)
        .map_or_else(|| id.to_owned(), |account| account.email.clone())
}
