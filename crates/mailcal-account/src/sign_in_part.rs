//! What a stored account document says of the sign-in alone, without what was chosen for the
//! account or learnt of it since.
//!
//! Two documents of one account that differ only outside this part sign it in equally well, so
//! losing the newer one costs a choice and no sign-in.

/// The keys at a document's root that [`AccountShape`](crate::AccountShape) reads.
const SHAPE: [&str; 5] = [
    "id",
    "capabilities",
    "links",
    "shared_store",
    "shared_mailbox",
];
/// The tables a provider's answers are kept in, beside the grant.
const PROVIDERS: [&str; 2] = ["microsoft", "google"];
/// Those answers. Each is asked for again when it is missing.
const ANSWERS: [&str; 2] = ["granted_scopes", "affiliation"];

/// The part of the document `config_toml` that signs the account in: its servers and its password
/// or grant. `None` for one that is not TOML.
#[must_use]
pub fn sign_in_part(config_toml: &str) -> Option<String> {
    let mut document: toml::Table = toml::from_str(config_toml).ok()?;
    for key in SHAPE {
        document.remove(key);
    }
    for provider in PROVIDERS {
        if let Some(table) = document
            .get_mut(provider)
            .and_then(toml::Value::as_table_mut)
        {
            for key in ANSWERS {
                table.remove(key);
            }
        }
    }
    toml::to_string(&document).ok()
}

#[cfg(test)]
#[path = "sign_in_part_tests.rs"]
mod tests;
