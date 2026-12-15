//! Where the signature library is stored: a file of its own beside `preferences.toml`. The library
//! and its rules belong to `mailcal_viewmodel`; which signature an account uses (for new messages,
//! and for replies and forwards) is a small per-account assignment that lives with the other
//! preferences ([`crate::Preferences::signature_assignments`]). See `docs/signatures.md`.
//!
//! **Why a separate file from `preferences.toml`.** A signature body carries its images inline as
//! base64 `data:` URIs, so it is the largest thing the app persists. Every preference write is a
//! read-modify-write of the whole file, so keeping signatures out of `preferences.toml` means
//! toggling a swipe action does not rewrite a logo's bytes.
//!
//! **Privacy.** A signature body is user content, and nothing here logs it (`docs/logging.md`).

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use mailcal_viewmodel::Signatures;

/// The library file's name, next to `preferences.toml` in the app data directory.
const FILE_NAME: &str = "signatures.toml";

/// The signature library's path inside the app data directory `base`.
#[must_use]
pub fn signatures_path(base: impl AsRef<Path>) -> PathBuf {
    base.as_ref().join(FILE_NAME)
}

/// Loads the signature library from `path`. A missing or unreadable/unparseable file yields an
/// empty library rather than an error, like [`load_preferences`](crate::load_preferences), this
/// is best-effort local state, and a host that cannot read it simply shows no signatures.
#[must_use]
pub fn load_signatures(path: impl AsRef<Path>) -> Signatures {
    fs::read_to_string(path)
        .ok()
        .and_then(|body| toml::from_str(&body).ok())
        .unwrap_or_default()
}

/// Writes the signature library to `path` as TOML, creating parent directories as needed.
///
/// Written beside it and renamed over it, as the preferences are: a file cut short reads as an
/// empty library, and the next save built on that read would write every signature away.
///
/// # Errors
///
/// Returns an [`io::Error`] if the parent directory or file cannot be written (a TOML
/// serialization failure is mapped to [`io::ErrorKind::InvalidData`]).
pub fn save_signatures(path: impl AsRef<Path>, signatures: &Signatures) -> io::Result<()> {
    let body = toml::to_string(signatures)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    crate::preferences::replace_file(path.as_ref(), &body)
}

#[cfg(test)]
mod tests {
    use mailcal_viewmodel::{SignatureId, Signatures, StoredSignature};

    use super::{load_signatures, save_signatures, signatures_path};

    fn id(value: &str) -> SignatureId {
        SignatureId::new(value).expect("valid id")
    }

    fn signature(name: &str) -> StoredSignature {
        StoredSignature {
            name: name.to_owned(),
            body_html: format!("<p>{name}</p>"),
            body_plain: name.to_owned(),
        }
    }

    #[test]
    fn a_library_round_trips_through_toml_with_its_order_preserved() {
        let dir = tempfile::tempdir().unwrap();
        // A data directory that does not exist yet, so the save has to make it.
        let path = signatures_path(dir.path().join("data"));

        let mut library = Signatures::default();
        // Inserted in an order the id sort would NOT produce, so the assertion below proves the
        // stored `order` is what a list renders: not the BTreeMap's key order.
        library.insert(id("zzz"), signature("Work"));
        library.insert(id("aaa"), signature("Personal"));
        save_signatures(&path, &library).unwrap();

        let reloaded = load_signatures(&path);
        let names: Vec<&str> = reloaded
            .ordered()
            .iter()
            .map(|(_, entry)| entry.name.as_str())
            .collect();
        assert_eq!(names, ["Work", "Personal"]);
        assert_eq!(
            reloaded.get(&id("aaa")).unwrap().body_html,
            "<p>Personal</p>"
        );
    }
}
