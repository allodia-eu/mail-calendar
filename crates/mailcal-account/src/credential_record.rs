//! The stored credential record (`docs/credential-record.md`, section 1), and the two conversions
//! between it and the TOML document an account is configured by.
//!
//! A host whose store keeps records hands every document through here, so where a refresh token
//! sits in one is known in one place.

use std::fmt;

use serde::{
    Deserialize,
    de::{Deserializer, Error as _, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Number, Value};

/// The format version this release writes, and the highest it reads.
const VERSION: u64 = 1;
/// The largest integer a record may hold: every JSON reader has it exactly.
const MAX_INTEGER: u64 = (1 << 53) - 1;
/// The key a grant's refresh token is kept under, in the record and in each of [`GRANTS`].
const REFRESH_TOKEN: &str = "refresh_token";
/// The tables of a document that hold a grant, and so a refresh token.
const GRANTS: [&[&str]; 6] = [
    &["microsoft"],
    &["google"],
    &["zoom"],
    &["allodia"],
    &["oauth"],
    &["jmap", "oauth"],
];

/// What a stored record gives back.
#[derive(Clone, PartialEq, Eq)]
pub enum StoredCredential {
    /// The account's document, its refresh token in place.
    Config(String),
    /// A newer release stored this sign-in: present nothing from it, and do not replace it.
    Newer,
    /// Nothing can be read from it: present nothing. A new sign-in may replace it.
    Unreadable,
}

impl fmt::Debug for StoredCredential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Config(_) => "Config(..)",
            Self::Newer => "Newer",
            Self::Unreadable => "Unreadable",
        })
    }
}

/// Why a document was not made into a record. No variant carries any of the document: it holds
/// the account's secrets, and a TOML parser quotes the line it stopped at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CredentialRecordError {
    /// The stored record is a newer release's, which is not replaced.
    #[error("a newer release stored this sign-in")]
    Newer,
    /// The document could not be given back whole from a record.
    #[error("the account's configuration cannot be stored as a record")]
    Document,
}

/// A record's bytes, read by the rules of section 1.
enum Reading {
    Record(Map<String, Value>),
    Newer,
    Unreadable,
}

/// The record to store for the document `config_toml`, over `current`, the record stored now.
///
/// # Errors
///
/// [`CredentialRecordError::Newer`] when `current` is a newer release's, and
/// [`CredentialRecordError::Document`] for a document that is not TOML, has a grant's table
/// without a refresh token, or has more than one such table.
pub fn credential_record_from_config(
    config_toml: &str,
    current: Option<&[u8]>,
) -> Result<Vec<u8>, CredentialRecordError> {
    let (token, host_data) = split(config_toml)?;
    let stored = match current.map(read) {
        Some(Reading::Newer) => return Err(CredentialRecordError::Newer),
        Some(Reading::Record(record)) => Some(record),
        Some(Reading::Unreadable) | None => None,
    };
    let (generation, mut record) = match stored {
        // The token stays, and with it everything known about it, unknown members included.
        Some(record) if text(&record, REFRESH_TOKEN) == token.as_deref() => {
            (generation_of(&record), record)
        }
        // Another token: every other member described the one it replaces.
        Some(record) => (
            (generation_of(&record) + 1).min(MAX_INTEGER),
            Map::default(),
        ),
        None => (1, Map::default()),
    };
    record.insert("v".to_owned(), VERSION.into());
    record.insert("generation".to_owned(), generation.into());
    if let Some(token) = token {
        record.insert(REFRESH_TOKEN.to_owned(), token.into());
    }
    record.insert("host_data".to_owned(), host_data.into());
    serde_json::to_vec(&record).map_err(|_| CredentialRecordError::Document)
}

/// The document the stored record `bytes` holds.
#[must_use]
pub fn config_from_credential_record(bytes: &[u8]) -> StoredCredential {
    match read(bytes) {
        Reading::Newer => StoredCredential::Newer,
        Reading::Unreadable => StoredCredential::Unreadable,
        Reading::Record(record) => {
            join(&record).map_or(StoredCredential::Unreadable, StoredCredential::Config)
        }
    }
}

/// Takes the refresh token out of a document: the token, and what is left as `host_data`.
fn split(config_toml: &str) -> Result<(Option<String>, String), CredentialRecordError> {
    let mut document: toml::Table =
        toml::from_str(config_toml).map_err(|_| CredentialRecordError::Document)?;
    let Some(grant) = only_grant(&mut document).map_err(|()| CredentialRecordError::Document)?
    else {
        return Ok((None, config_toml.to_owned()));
    };
    match grant.remove(REFRESH_TOKEN) {
        Some(toml::Value::String(token)) if !token.is_empty() => {
            let host_data =
                toml::to_string(&document).map_err(|_| CredentialRecordError::Document)?;
            Ok((Some(token), host_data))
        }
        _ => Err(CredentialRecordError::Document),
    }
}

/// Puts the record's refresh token back where [`split`] took it from.
fn join(record: &Map<String, Value>) -> Option<String> {
    let host_data = text(record, "host_data")?;
    let mut document: toml::Table = toml::from_str(host_data).ok()?;
    let token = text(record, REFRESH_TOKEN);
    match (only_grant(&mut document).ok()?, token) {
        (None, None) => Some(host_data.to_owned()),
        (Some(grant), Some(token)) => {
            grant.insert(REFRESH_TOKEN.to_owned(), token.to_owned().into());
            toml::to_string(&document).ok()
        }
        _ => None,
    }
}

/// The one table of `document` that holds a grant, or an error when there are several: the record
/// has room for one refresh token.
fn only_grant(document: &mut toml::Table) -> Result<Option<&mut toml::Table>, ()> {
    let mut held = GRANTS
        .into_iter()
        .filter(|path| table_at(document, path).is_some());
    match (held.next(), held.next()) {
        (None, _) => Ok(None),
        (Some(path), None) => Ok(table_at(document, path)),
        (Some(_), Some(_)) => Err(()),
    }
}

fn table_at<'a>(document: &'a mut toml::Table, path: &[&str]) -> Option<&'a mut toml::Table> {
    path.iter()
        .try_fold(document, |table, key| table.get_mut(*key)?.as_table_mut())
}

fn read(bytes: &[u8]) -> Reading {
    let parsed = serde_json::from_slice::<NoRepeats>(bytes);
    let Ok(Value::Object(record)) = serde_json::from_slice::<Value>(bytes) else {
        return Reading::Unreadable;
    };
    // First, whatever else is wrong with it: what a later version allows is not known here.
    match integer(&record, "v") {
        Some(VERSION) => {}
        Some(version) if version > VERSION => return Reading::Newer,
        _ => return Reading::Unreadable,
    }
    if parsed.is_ok() && well_formed(&record) {
        Reading::Record(record)
    } else {
        Reading::Unreadable
    }
}

/// Whether every member this release knows has a value section 1 allows it.
fn well_formed(record: &Map<String, Value>) -> bool {
    let absent = |name: &str| record.get(name).is_none_or(Value::is_null);
    let time = |name: &str| absent(name) || integer(record, name).is_some();
    let token = |name: &str| absent(name) || text(record, name).is_some_and(|it| !it.is_empty());
    let flag = |name: &str| absent(name) || record[name].is_boolean();
    let tally = |name: &str, count: &str, times: &[&str]| {
        absent(name)
            || record[name].as_object().is_some_and(|it| {
                integer(it, count).is_some_and(|count| count >= 1)
                    && times.iter().all(|time| integer(it, time).is_some())
            })
    };
    integer(record, "generation").is_some_and(|generation| generation >= 1)
        && token(REFRESH_TOKEN)
        && token("access_token")
        // These two describe the access token, and a refresh is timed by them.
        && ["obtained_at", "expires_at"]
            .into_iter()
            .all(|name| absent(name) == absent("access_token"))
        && (absent("host_data") || text(record, "host_data").is_some())
        && [
            "obtained_at",
            "expires_at",
            "recovered_at",
            "not_before",
            "failing_since",
        ]
        .into_iter()
        .all(time)
        && flag("access_refused")
        && flag("notice")
        && tally("sending", "tries", &["last"])
        && tally("refusals", "count", &["first", "last"])
}

fn generation_of(record: &Map<String, Value>) -> u64 {
    integer(record, "generation").unwrap_or(1)
}

fn text<'a>(record: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    record.get(name)?.as_str()
}

fn integer(record: &Map<String, Value>, name: &str) -> Option<u64> {
    record
        .get(name)
        .and_then(Value::as_number)
        .and_then(Number::as_u64)
        .filter(|value| *value <= MAX_INTEGER)
}

/// JSON in which no object names a member twice. [`Value`] keeps the last of two and says
/// nothing.
struct NoRepeats;

impl<'de> Deserialize<'de> for NoRepeats {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(NoRepeatsVisitor)
    }
}

struct NoRepeatsVisitor;

impl<'de> Visitor<'de> for NoRepeatsVisitor {
    type Value = NoRepeats;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("JSON without repeated names")
    }

    fn visit_bool<E>(self, _: bool) -> Result<NoRepeats, E> {
        Ok(NoRepeats)
    }

    fn visit_i64<E>(self, _: i64) -> Result<NoRepeats, E> {
        Ok(NoRepeats)
    }

    fn visit_u64<E>(self, _: u64) -> Result<NoRepeats, E> {
        Ok(NoRepeats)
    }

    fn visit_f64<E>(self, _: f64) -> Result<NoRepeats, E> {
        Ok(NoRepeats)
    }

    fn visit_str<E>(self, _: &str) -> Result<NoRepeats, E> {
        Ok(NoRepeats)
    }

    fn visit_unit<E>(self) -> Result<NoRepeats, E> {
        Ok(NoRepeats)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<NoRepeats, A::Error> {
        while items.next_element::<NoRepeats>()?.is_some() {}
        Ok(NoRepeats)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<NoRepeats, A::Error> {
        let mut names = std::collections::HashSet::new();
        while let Some(name) = members.next_key::<String>()? {
            if !names.insert(name) {
                return Err(A::Error::custom("a name occurs twice"));
            }
            members.next_value::<NoRepeats>()?;
        }
        Ok(NoRepeats)
    }
}

#[cfg(test)]
#[path = "credential_record_tests.rs"]
mod tests;
