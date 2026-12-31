//! What a launch opens: the stored accounts, or what a development build was asked for instead.

/// The keyring namespace and the store's directory of [`BootMode::FirstRun`].
#[cfg(any(debug_assertions, feature = "dev-harness"))]
pub(super) const FIRST_RUN: &str = "dev-first-run";

/// What this launch opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BootMode {
    Accounts,
    /// The accounts added by hand on a namespace of its own, [`FIRST_RUN`], which starts empty.
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    FirstRun,
    #[cfg(debug_assertions)]
    Demo,
    #[cfg(debug_assertions)]
    StalwartJmap,
    /// The same harness over JMAP as **two** accounts ([`crate::dev_account`]).
    #[cfg(debug_assertions)]
    StalwartMulti,
    #[cfg(debug_assertions)]
    StalwartImap,
    /// Alice's mailbox beside two calendar-and-contacts accounts ([`crate::dev_account`]).
    #[cfg(debug_assertions)]
    StalwartLinked,
    /// The seeded, offline screenshot dataset ([`crate::showcase`]).
    #[cfg(any(debug_assertions, feature = "dev-harness"))]
    Showcase,
}

#[cfg(debug_assertions)]
pub(super) fn boot_mode() -> Result<BootMode, String> {
    resolve_boot_mode(
        std::env::var("MAILCAL_DEV_ACCOUNT").ok().as_deref(),
        crate::showcase::is_on(),
    )
}

#[cfg(all(not(debug_assertions), feature = "dev-harness"))]
pub(super) fn boot_mode() -> Result<BootMode, String> {
    resolve_optimised_boot_mode(
        std::env::var("MAILCAL_DEV_ACCOUNT").ok().as_deref(),
        crate::showcase::is_on(),
    )
}

/// What an optimised `dev-harness` build boots: no canned account is compiled into it.
#[cfg(any(test, all(not(debug_assertions), feature = "dev-harness")))]
fn resolve_optimised_boot_mode(value: Option<&str>, showcase: bool) -> Result<BootMode, String> {
    if showcase {
        return Ok(BootMode::Showcase);
    }
    match value {
        None | Some("personal") => Ok(BootMode::Accounts),
        Some("first-run") => Ok(BootMode::FirstRun),
        Some(other) => Err(format!(
            "MAILCAL_DEV_ACCOUNT={other} is unavailable in an optimised development build; use \
             first-run, personal or showcase"
        )),
    }
}

#[cfg(not(any(debug_assertions, feature = "dev-harness")))]
pub(super) const fn boot_mode() -> Result<BootMode, String> {
    Ok(BootMode::Accounts)
}

/// Showcase wins over a dev account, because the two say different things and only one of them is
/// safe to get wrong: a capture run that quietly opened the harness would photograph a mailbox
/// nobody wrote the copy for, and one that quietly opened `personal` would photograph real mail.
///
/// An unrecognised value is an **error**, never a fall-through to the stored accounts. The switch
/// is offered by `scripts/dev/boot.sh` for every platform, so a mode this client has not
/// implemented arrives here routinely; and answering it by opening the developer's own mailbox
/// looks, to the operator who asked for a harness, exactly like a harness that seeded nothing.
#[cfg(debug_assertions)]
fn resolve_boot_mode(value: Option<&str>, showcase: bool) -> Result<BootMode, String> {
    if showcase {
        return Ok(BootMode::Showcase);
    }
    match value {
        None | Some("personal") => Ok(BootMode::Accounts),
        Some("first-run") => Ok(BootMode::FirstRun),
        Some("demo") => Ok(BootMode::Demo),
        Some("stalwart") => Ok(BootMode::StalwartJmap),
        Some("stalwart-multi") => Ok(BootMode::StalwartMulti),
        Some("stalwart-imap") => Ok(BootMode::StalwartImap),
        Some("stalwart-linked") => Ok(BootMode::StalwartLinked),
        Some(other) => Err(format!(
            "MAILCAL_DEV_ACCOUNT={other} is not a fixture this client can boot \
             (first-run, demo, stalwart, stalwart-multi, stalwart-imap, stalwart-linked, personal)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{data_dir, store_dir},
        BootMode, resolve_boot_mode, resolve_optimised_boot_mode,
    };

    #[test]
    fn only_known_debug_values_select_fixture_accounts() {
        assert_eq!(resolve_boot_mode(Some("demo"), false), Ok(BootMode::Demo));
        assert_eq!(
            resolve_boot_mode(Some("stalwart"), false),
            Ok(BootMode::StalwartJmap)
        );
        assert_eq!(
            resolve_boot_mode(Some("stalwart-multi"), false),
            Ok(BootMode::StalwartMulti)
        );
        assert_eq!(
            resolve_boot_mode(Some("stalwart-imap"), false),
            Ok(BootMode::StalwartImap)
        );
        assert_eq!(
            resolve_boot_mode(Some("stalwart-linked"), false),
            Ok(BootMode::StalwartLinked)
        );
    }

    /// Only an explicit request opens the developer's own mailbox.
    #[test]
    fn the_stored_accounts_need_asking_for() {
        assert_eq!(resolve_boot_mode(None, false), Ok(BootMode::Accounts));
        assert_eq!(
            resolve_boot_mode(Some("personal"), false),
            Ok(BootMode::Accounts)
        );
    }

    /// `boot.sh` offers every mode on every platform, so a fixture this client has not implemented
    /// arrives here in normal use. Answering it with the stored accounts shows the operator their
    /// real mail under the impression it is a harness seeded with nothing.
    #[test]
    fn an_unimplemented_fixture_refuses_instead_of_opening_real_accounts() {
        let refusal = resolve_boot_mode(Some("stalwart-quad"), false)
            .expect_err("an unimplemented fixture must not resolve to a boot mode");
        assert!(refusal.contains("stalwart-quad"), "{refusal}");
        assert!(refusal.contains("stalwart-multi"), "{refusal}");
    }

    #[test]
    fn a_first_run_opens_a_store_of_its_own_in_either_development_build() {
        for resolve in [resolve_boot_mode, resolve_optimised_boot_mode] {
            assert_eq!(resolve(Some("first-run"), false), Ok(BootMode::FirstRun));
        }
        let own = store_dir(BootMode::FirstRun).expect("a store on disk");
        assert_ne!(own, data_dir(None));
    }

    #[test]
    fn an_optimised_build_refuses_the_canned_accounts_it_does_not_carry() {
        for canned in ["demo", "stalwart", "stalwart-imap"] {
            let refusal =
                resolve_optimised_boot_mode(Some(canned), false).expect_err("no canned account");
            assert!(refusal.contains(canned), "{refusal}");
        }
        assert_eq!(
            resolve_optimised_boot_mode(Some("first-run"), true),
            Ok(BootMode::Showcase)
        );
        assert_eq!(
            resolve_optimised_boot_mode(None, false),
            Ok(BootMode::Accounts)
        );
    }

    #[test]
    fn showcase_outranks_every_dev_account_including_personal() {
        assert_eq!(resolve_boot_mode(None, true), Ok(BootMode::Showcase));
        assert_eq!(
            resolve_boot_mode(Some("stalwart"), true),
            Ok(BootMode::Showcase)
        );
        // The one that matters: a capture run must never open the developer's real accounts.
        assert_eq!(
            resolve_boot_mode(Some("personal"), true),
            Ok(BootMode::Showcase)
        );
    }
}
