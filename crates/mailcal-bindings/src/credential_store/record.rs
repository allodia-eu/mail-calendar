//! The stored credential record's two conversions, exported for a host whose store keeps records
//! (`docs/credential-record.md`). `mailcal-account` owns them; this file only carries them over
//! the FFI.

/// Why an account's document was not made into a record. Neither says anything of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Error, thiserror::Error)]
pub enum CredentialRecordError {
    /// The stored record is a newer release's, which is not replaced.
    #[error("a newer release stored this sign-in")]
    Newer,
    /// The document could not be given back whole from a record.
    #[error("the account's configuration cannot be stored as a record")]
    Document,
}

impl From<mailcal_account::CredentialRecordError> for CredentialRecordError {
    fn from(error: mailcal_account::CredentialRecordError) -> Self {
        match error {
            mailcal_account::CredentialRecordError::Newer => Self::Newer,
            mailcal_account::CredentialRecordError::Document => Self::Document,
        }
    }
}

/// What a stored record gives back.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum StoredCredential {
    /// The account's document, as the core takes it at launch.
    Config {
        /// The document. It holds the account's secrets.
        config_toml: String,
    },
    /// A newer release stored this sign-in: present nothing from it, and do not replace it.
    Newer,
    /// Nothing can be read from it: present nothing. A new sign-in may replace it.
    Unreadable,
}

impl From<mailcal_account::StoredCredential> for StoredCredential {
    fn from(stored: mailcal_account::StoredCredential) -> Self {
        match stored {
            mailcal_account::StoredCredential::Config(config_toml) => Self::Config { config_toml },
            mailcal_account::StoredCredential::Newer => Self::Newer,
            mailcal_account::StoredCredential::Unreadable => Self::Unreadable,
        }
    }
}

/// The record to store for the document `config_toml`, over `current`, the record stored now.
///
/// # Errors
///
/// [`CredentialRecordError`] when `current` is a newer release's, or the document could not be
/// given back whole. The host refuses the write.
#[uniffi::export]
pub fn credential_record_from_config(
    config_toml: String,
    current: Option<Vec<u8>>,
) -> Result<Vec<u8>, CredentialRecordError> {
    mailcal_account::credential_record_from_config(&config_toml, current.as_deref())
        .map_err(Into::into)
}

/// The document the stored record `record` holds.
#[uniffi::export]
#[must_use]
pub fn config_from_credential_record(record: Vec<u8>) -> StoredCredential {
    mailcal_account::config_from_credential_record(&record).into()
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
