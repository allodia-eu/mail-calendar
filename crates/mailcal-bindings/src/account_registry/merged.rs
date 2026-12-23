//! The settings an account keeps when its sign-in is replaced.

use mailcal_account::{AccountShape, Capabilities};

use crate::ConnectedAccount;

/// The settings `replacement` is kept with, where the account is `now`: those it has now, with
/// what `replacement` changed on purpose since they were `since`. Compared use by use and link by
/// link, so a change of one leaves the others as they are now.
pub(super) fn with_settings(
    replacement: &ConnectedAccount,
    since: &AccountShape,
    now: &ConnectedAccount,
) -> AccountShape {
    fn changed<T: Clone + PartialEq>(replacement: &T, since: &T, now: &T) -> T {
        if replacement == since {
            now
        } else {
            replacement
        }
        .clone()
    }
    let wanted = replacement.shape();
    let mut settings = now.shape().clone();
    settings.id = settings.id.or_else(|| wanted.id.clone());
    if wanted.capabilities != since.capabilities {
        let mut before = now.clone();
        *before.shape_mut() = since.clone();
        settings.capabilities = Some(uses(
            &replacement.capabilities(),
            &before.capabilities(),
            &now.capabilities(),
        ));
    }
    let (links, from) = (&wanted.links, &since.links);
    settings.links.calendar = changed(&links.calendar, &from.calendar, &settings.links.calendar);
    settings.links.contacts = changed(&links.contacts, &from.contacts, &settings.links.contacts);
    settings.links.mail = changed(&links.mail, &from.mail, &settings.links.mail);
    settings.shared_stores = changed(
        &wanted.shared_stores,
        &since.shared_stores,
        &settings.shared_stores,
    );
    settings
}

/// `now`, with each use `wanted` has over `since` and without each it lacks.
fn uses(wanted: &Capabilities, since: &Capabilities, now: &Capabilities) -> Capabilities {
    now.iter()
        .filter(|&used| wanted.contains(used) || !since.contains(used))
        .chain(wanted.iter().filter(|&used| !since.contains(used)))
        .collect()
}

#[cfg(test)]
mod tests {
    use mailcal_account::{AccountLinks, Capability};

    use super::*;

    const CONFIG: &str = r#"
[imap]
addr = "127.0.0.1:1"
server_name = "localhost"
username = "alice@example.org"
password = "pw"

[caldav]
base_url = "http://127.0.0.1:1/dav"
username = "alice"
password = "pw"
"#;

    fn account(uses: &[Capability], links: &AccountLinks) -> ConnectedAccount {
        let mut config = mailcal_account::load_str(CONFIG).unwrap();
        config.shape.capabilities = Some(uses.iter().copied().collect());
        config.shape.links = links.clone();
        ConnectedAccount::imap_account(config)
    }

    fn linked(calendar: Option<&str>, contacts: Option<&str>) -> AccountLinks {
        let id = |id: &str| engine_api::AccountId::try_from(id).unwrap();
        AccountLinks {
            calendar: calendar.map(id),
            contacts: contacts.map(id),
            mail: None,
        }
    }

    /// A use switched off while the sign-in was out, and another the sign-in takes away.
    #[test]
    fn each_use_is_taken_from_whichever_changed_it() {
        use Capability::{Calendar, Contacts, Mail};
        let none = linked(None, None);
        let since = account(&[Mail, Calendar, Contacts], &none).shape().clone();
        let replacement = account(&[Mail, Contacts], &none);
        let now = account(&[Mail, Calendar], &none);

        let kept = with_settings(&replacement, &since, &now);

        assert_eq!(kept.capabilities, Some([Mail].into_iter().collect()));
    }

    #[test]
    fn each_link_is_taken_from_whichever_changed_it() {
        let uses = [Capability::Mail];
        let since = account(&uses, &linked(None, None)).shape().clone();
        let replacement = account(&uses, &linked(Some("moved"), None));
        let now = account(&uses, &linked(None, Some("set")));

        let kept = with_settings(&replacement, &since, &now);

        assert_eq!(kept.links, linked(Some("moved"), Some("set")));
    }

    #[test]
    fn a_replacement_that_changes_nothing_keeps_the_settings_there_are() {
        let since = account(&[Capability::Mail], &linked(None, None));
        let now = account(
            &[Capability::Mail, Capability::Calendar],
            &linked(None, Some("set")),
        );
        assert_eq!(&with_settings(&since, since.shape(), &now), now.shape());
    }
}
