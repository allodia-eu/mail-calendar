//! Writing an account's config in the secure store's TOML shape: the one place its stored form
//! is produced, beside the reading in `config`.

use super::{AccountConfig, ConfigError, ConnectionSecurity};

impl AccountConfig {
    /// Serializes the account to the secure-store TOML shape, including its redacted-in-memory
    /// credentials. Manual construction keeps [`Secret`](crate::Secret) deliberately
    /// non-serializable, so a caller cannot accidentally serialize one outside this explicit
    /// storage boundary.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::Serialize`] if TOML encoding fails.
    pub fn to_toml(&self) -> Result<String, ConfigError> {
        let mut root = toml::Table::new();
        self.shape.write_into(&mut root);
        if let Some(account) = &self.imap {
            let mut imap = server_table(&account.addr, &account.server_name, account.security);
            imap.insert("username".into(), account.username.clone().into());
            if let Some(password) = &account.password {
                imap.insert("password".into(), password.expose().to_owned().into());
            }
            crate::managesieve::write_into(&mut imap, account);
            root.insert("imap".into(), imap.into());
        }

        if let Some(smtp) = &self.smtp {
            root.insert(
                "smtp".into(),
                server_table(&smtp.addr, &smtp.server_name, smtp.security).into(),
            );
        }
        if let Some(caldav) = &self.caldav {
            let mut table = toml::Table::new();
            table.insert("base_url".into(), caldav.base_url.clone().into());
            table.insert("username".into(), caldav.username.clone().into());
            if let Some(password) = &caldav.password {
                table.insert("password".into(), password.expose().to_owned().into());
            }
            root.insert("caldav".into(), table.into());
        }
        if let Some(carddav) = &self.carddav {
            let mut table = toml::Table::new();
            table.insert("base_url".into(), carddav.base_url.clone().into());
            table.insert("username".into(), carddav.username.clone().into());
            if let Some(password) = &carddav.password {
                table.insert("password".into(), password.expose().to_owned().into());
            }
            root.insert("carddav".into(), table.into());
        }
        if let Some(grant) = &self.oauth {
            root.insert("oauth".into(), grant.to_table().into());
        }
        if let Some(login) = &self.nextcloud {
            root.insert("nextcloud".into(), login.to_table().into());
        }
        if !self.certificate_exceptions.is_empty() {
            let exceptions: Vec<toml::Value> = self
                .certificate_exceptions
                .iter()
                .map(|exception| exception.to_table().into())
                .collect();
            root.insert("certificate_exception".into(), exceptions.into());
        }
        Ok(toml::to_string(&root)?)
    }
}

fn server_table(addr: &str, server_name: &str, security: ConnectionSecurity) -> toml::Table {
    let mut table = toml::Table::new();
    table.insert("addr".into(), addr.to_owned().into());
    table.insert("server_name".into(), server_name.to_owned().into());
    if security == ConnectionSecurity::StartTls {
        table.insert("security".into(), "starttls".into());
    }
    table
}
