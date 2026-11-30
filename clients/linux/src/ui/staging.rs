//! Where a composer's staged files live and when they go (`docs/sending.md`, "What a forward
//! carries", rule 5).
//!
//! A composer stages the original's files under `composer-<pid>-<composition>`, and an Outbox edit
//! under `outbox-edit-<pid>-<op>`, in the app's directory under the user's cache. Discard deletes
//! the composer's own directory at once. Every other close leaves it, because a send or a save
//! reads the files after the composer has handed them over; the launch sweep deletes what an
//! earlier process left, before any composer can open.

use std::{
    fs,
    path::{Path, PathBuf},
};

const PREFIXES: [&str; 2] = ["composer-", "outbox-edit-"];

/// The app's directory under the user's cache.
pub(super) fn root() -> PathBuf {
    gtk::glib::user_cache_dir().join("mailcal")
}

/// The staging directory this process names for a composer.
pub(super) fn composer_dir(composition: &str) -> PathBuf {
    root().join(format!("composer-{}-{composition}", std::process::id()))
}

/// The staging directory this process names for an Outbox edit.
pub(super) fn outbox_edit_dir(op: u64) -> PathBuf {
    root().join(format!("outbox-edit-{}-{op}", std::process::id()))
}

/// Deletes a discarded composer's staged files. Only the directory this process named for it.
pub(super) fn discard(composition: &str) {
    let _ = fs::remove_dir_all(composer_dir(composition));
}

/// Deletes the staging directories of every process but this one, at launch.
pub(crate) fn sweep() {
    sweep_in(&root(), std::process::id());
}

/// Only directories named the way the app names them are touched, and never `own_pid`'s.
fn sweep_in(root: &Path, own_pid: u32) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(staged_by) else {
            continue;
        };
        if pid != own_pid && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The pid in a staging directory's name, or `None` for any other name.
fn staged_by(name: &str) -> Option<u32> {
    let rest = PREFIXES
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))?;
    let (pid, tail) = rest.split_once('-')?;
    (!tail.is_empty()).then(|| pid.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(root: &Path, name: &str) -> PathBuf {
        let path = root.join(name);
        fs::create_dir_all(&path).expect("a directory");
        fs::write(path.join("file.txt"), b"bytes").expect("a staged file");
        path
    }

    #[test]
    fn a_name_is_staged_only_in_the_apps_own_shape() {
        assert_eq!(staged_by("composer-42-composer-7"), Some(42));
        assert_eq!(staged_by("outbox-edit-42-9"), Some(42));
        for other in [
            "composer-",
            "composer-x-1",
            "composer-42",
            "composer-42-",
            "outbox-42-1",
            "drafts",
        ] {
            assert_eq!(staged_by(other), None, "{other}");
        }
    }

    #[test]
    fn the_launch_sweep_deletes_other_processes_directories_and_nothing_else() {
        let root = tempfile::tempdir().expect("a root");
        let old_composer = dir(root.path(), "composer-1-composer-3");
        let old_edit = dir(root.path(), "outbox-edit-1-5");
        let own = dir(root.path(), "composer-2-composer-4");
        let foreign = dir(root.path(), "avatars");
        let lookalike = dir(root.path(), "composer-notes");
        fs::write(root.path().join("composer-1-file"), b"not a directory").expect("a file");

        sweep_in(root.path(), 2);

        assert!(!old_composer.exists() && !old_edit.exists());
        assert!(own.exists() && foreign.exists() && lookalike.exists());
        assert!(root.path().join("composer-1-file").exists());
    }

    #[test]
    fn a_missing_root_sweeps_nothing() {
        sweep_in(Path::new("/nonexistent-mailcal-root"), 1);
    }

    #[test]
    fn discard_deletes_this_composers_directory_alone() {
        let ours = dir(
            &root(),
            &format!("composer-{}-discard-test-a", std::process::id()),
        );
        let other = dir(
            &root(),
            &format!("composer-{}-discard-test-b", std::process::id()),
        );
        discard("discard-test-a");
        assert!(!ours.exists());
        assert!(other.exists());
        discard("discard-test-b");
        assert!(!other.exists());
    }
}
