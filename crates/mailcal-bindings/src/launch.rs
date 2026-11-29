//! What a host shows while work it asked for runs: the core still opening, and work that holds a
//! control.

/// How long, in milliseconds, a host lets [`crate::MailcalApp::new_accounts`] run before its launch
/// view says the mailbox is being opened (`docs/boot-sequence.md`). Until then the window is a
/// blank page: a normal open takes up to about a second on a desktop, and a label raised and
/// removed within it reads as flicker rather than as a fast launch. A store migration after an
/// update takes longer, and that is the wait this is for.
#[uniffi::export]
#[must_use]
pub fn launch_status_after_ms() -> u32 {
    2000
}

/// How long, in milliseconds, work may run before a control it holds is drawn held
/// (`docs/waiting.md` rule 8). A held control is refused at once, but looks as it did until then,
/// so work that ends sooner (a switch written, a list read) draws nothing disabled; the control
/// that was pressed shows that it runs at once. The same threshold as the reading view's loading
/// indicator.
#[uniffi::export]
#[must_use]
pub fn held_look_after_ms() -> u32 {
    u32::try_from(mailcal_app::QUICK_WORK.as_millis()).unwrap_or(u32::MAX)
}

/// Whether boot can read a stored account `config`: the same parse and id derivation
/// [`crate::MailcalApp::new_accounts`] runs, with no token source built and nothing registered.
///
/// A host asks before it removes an entry it believes is beyond recovery, so that only a config the
/// core itself leaves out is ever removed.
#[uniffi::export]
#[must_use]
pub fn stored_account_is_readable(config: String) -> bool {
    crate::boot::StoredConfig::parse(&config).is_ok()
}

#[cfg(test)]
mod tests {
    use super::stored_account_is_readable;

    #[test]
    fn only_a_config_boot_can_open_is_readable() {
        let config = mailcal_account::JmapAccountConfig {
            email: "reader@example.com".to_owned(),
            base_url: "https://jmap.example.com".to_owned(),
            password: Some(mailcal_account::Secret::new("pw".to_owned())),
            token: None,
            oauth: None,
            shape: mailcal_account::AccountShape::default(),
        }
        .to_toml()
        .expect("serializable config");
        let first_line = config.lines().next().expect("a first line").to_owned();

        assert!(stored_account_is_readable(config));
        assert!(!stored_account_is_readable(first_line));
        assert!(!stored_account_is_readable(String::new()));
    }
}
